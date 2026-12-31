// The interface with stand-ins for the part suppliers, for trying it without keys and without network:
//
//   node ui/tests/parts-stand-in.mjs [port]        (5187 when left out)
//
// It is the development server, except that what goes to a supplier is answered here with parts that do
// not exist. The keys it accepts: `test-key` for Mouser, `test-id` and `test-secret` for Digi-Key.
// Words with a meaning: `limit` (no more requests), `down` (the service fails), `slow` (takes 3 s).

import { createServer } from 'node:http';
import { server as real } from '../../scripts/dev-server.mjs';

const answer = (body, status = 200, headers = {}) => ({ status, headers, body: typeof body === 'string' ? body : JSON.stringify(body) });

/** Made-up parts: [part number, maker, description, package, price, stock, smallest quantity]. */
const PARTS = [
  ['NE555DR-X', 'Example Semiconductors', 'IC OSC SINGLE TIMER 100KHZ 8SOIC', '8-SOIC (0.154", 3.90mm Width)', 0.41, 2648, 1],
  ['NE555P-X', 'Example Semiconductors', 'IC OSC SINGLE TIMER 100KHZ 8DIP', '8-DIP (0.300", 7.62mm)', 0.52, 12, 1],
  ['XR0603-1K', 'Example Passives', 'RES 1K OHM 1% 1/10W 0603', '0603 (1608 Metric)', 0.09, 90000, 1],
  ['XR0603-10K', 'Example Passives', 'RES 10K OHM 1% 1/10W 0603', '0603 (1608 Metric)', 0.09, 184000, 1],
  ['XR0603-47K', 'Example Passives', 'RES 47K OHM 1% 1/10W 0603', '0603 (1608 Metric)', 0.09, 0, 1],
  ['XR0603-330R', 'Example Passives', 'RES 330 OHM 1% 1/10W 0603', '0603 (1608 Metric)', 0.09, 51000, 10],
  ['XC0603-100N', 'Example Passives', 'CAP CER 0.1UF 50V X7R 0603', '0603 (1608 Metric)', 0.08, 700000, 1],
  ['XN-60', 'Example Semiconductors', 'MOSFET N-CH 60V 300MA SOT-23', 'TO-236-3, SC-59, SOT-23-3', 0.14, 32000, 1],
  ['XB-ANGLE', 'Example Metalwork', 'BRACKET STEEL 20MM', 'Nonstandard', 1.2, 40, 1],
];
const find = (words) => {
  const all = words.toLowerCase().split(/[\s|]+/).filter(Boolean);
  return PARTS.filter(([mpn, , text]) => words.includes('|') || all.length === 1 ? all.some((w) => `${mpn} ${text} 999-${mpn} 999-${mpn}-nd`.toLowerCase().includes(w)) : all.every((w) => `${mpn} ${text}`.toLowerCase().includes(w)));
};
const steps = (price, first) => [[first, 1], [100, 0.4], [1000, 0.2]].map(([q, f]) => [q, Math.round(price * f * 1e4) / 1e4]);

function mouser(url, asked) {
  const error = (Code, Message, PropertyName, status) => answer({ Errors: [{ Id: 0, Code, Message, ResourceKey: Code, PropertyName }], SearchResults: null }, status);
  if (url.searchParams.get('apiKey') !== 'test-key') return error('InvalidIdentifier', 'Invalid unique identifier.', 'API Key', 200);
  const body = JSON.parse(asked.body);
  const words = body.SearchByKeywordRequest?.keyword || body.SearchByPartRequest?.mouserPartNumber || '';
  if (words === 'limit') return error('MaxCallPerDay', 'Maximum calls per day exceeded.', 'API Key', 403);
  const Parts = find(words).map(([mpn, maker, text, , price, stock, min]) => ({
    MouserPartNumber: `999-${mpn}`, ManufacturerPartNumber: mpn, Manufacturer: maker, Description: text, AvailabilityInStock: String(stock), Min: String(min), Mult: '1', LifecycleStatus: null,
    DataSheetUrl: `https://example.com/${mpn}.pdf`, ProductDetailUrl: `https://example.com/mouser/${mpn}`, PriceBreaks: steps(price, min).map(([Quantity, p]) => ({ Quantity, Price: `${String(p).replace('.', ',')} €`, Currency: 'EUR' })),
  }));
  return answer({ Errors: [], SearchResults: { NumberOfResult: Parts.length, Parts } });
}

function digikey(url, asked) {
  if (url.pathname === '/v1/oauth2/token') {
    const form = new URLSearchParams(asked.body);
    return form.get('client_id') === 'test-id' && form.get('client_secret') === 'test-secret' ? answer({ access_token: 'stand-in', expires_in: 599, token_type: 'Bearer' }) : answer({ ErrorMessage: 'Invalid clientId' }, 401);
  }
  if (asked.headers.authorization !== 'Bearer stand-in') return answer({}, 401);
  const words = JSON.parse(asked.body).Keywords;
  if (words === 'limit') return answer({ detail: 'Daily limit' }, 429, { 'retry-after': '40' });
  const currency = asked.headers['x-digikey-locale-currency'] || 'USD';
  const Products = find(words).map(([mpn, maker, text, pack, price, stock, min]) => ({
    ManufacturerProductNumber: mpn, Manufacturer: { Name: maker }, Description: { ProductDescription: text }, DatasheetUrl: `https://example.com/${mpn}.pdf`, ProductUrl: `https://example.com/digikey/${mpn}`,
    ProductStatus: { Status: 'Active' }, QuantityAvailable: stock, Parameters: [{ ParameterText: 'Package / Case', ValueText: pack }],
    ProductVariations: [{ DigiKeyProductNumber: `999-${mpn}-ND`, PackageType: { Name: 'Cut Tape (CT)' }, QuantityAvailableforPackageType: stock * 2, MinimumOrderQuantity: min, StandardPackage: 1,
      StandardPricing: steps(price * 0.95, min).map(([BreakQuantity, UnitPrice]) => ({ BreakQuantity, UnitPrice })) }],
  }));
  return answer({ Products, ExactMatches: [], SearchLocaleUsed: { Site: 'NL', Language: 'en', Currency: currency } });
}

function lcsc(url) {
  const words = url.searchParams.get('q') || url.searchParams.get('search') || '';
  if (words === 'limit') return answer({ error: 'Too many requests' }, 429);
  const full = url.pathname.endsWith('list.json');
  return answer({ components: find(words).map(([mpn, , text, pack, price, stock], i) => ({
    lcsc: 900000000 + PARTS.findIndex((p) => p[0] === mpn), mfr: mpn, package: pack.split(' ')[0], description: text, stock: stock * 3, is_basic: i === 0,
    price: full ? steps(price / 2, 1).map(([q, p], n, all) => `${q}-${all[n + 1] ? all[n + 1][0] - 1 : ''}:${p}`).join(',') : price / 2,
  })) });
}

const HOSTS = { 'api.mouser.com': mouser, 'api.digikey.com': digikey, 'jlcsearch.tscircuit.com': lcsc };

/** The reply to a request { url, method, headers, body }, or null when it is for another host. */
export async function reply(asked) {
  const url = new URL(asked.url);
  const from = HOSTS[url.hostname];
  if (!from) return null;
  const words = `${asked.url} ${asked.body || ''}`;
  if (/\bdown\b/.test(words)) return answer('<html>', 503);
  if (/\bslow\b/.test(words)) await new Promise((r) => setTimeout(r, 3000));
  return from(url, asked);
}

export const server = createServer(async (req, res) => {
  // Parts that do not exist have no symbol at EasyEDA either.
  if (req.url.startsWith('/proxy?url=') && decodeURIComponent(req.url).includes('//easyeda.com/')) return res.writeHead(200, { 'content-type': 'application/json' }).end('{"success":false,"message":"Component not found"}');
  if (req.method !== 'POST' || req.url !== '/proxy') return real.emit('request', req, res);
  let text = '';
  for await (const chunk of req) text += chunk;
  const r = await reply(JSON.parse(text));
  if (!r) return res.writeHead(403).end('Host not allowed');
  res.writeHead(r.status, { 'content-type': 'application/json', 'x-passed-on': '1', ...r.headers }).end(r.body);
});

if (process.argv[1]?.endsWith('parts-stand-in.mjs')) {
  const port = Number(process.argv[2] || 5187);
  server.listen(port, '127.0.0.1', () => console.log(`Electura with stand-ins for suppliers: http://localhost:${port}`));
}
