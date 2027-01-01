// A stand-in for a web service in the format of KiCad's HTTP libraries, with made-up parts. By itself, to
// try the app by hand: node ui/tests/team-service.mjs 5193 [token]
import { createServer } from 'node:http';

const field = (value) => ({ value, visible: 'False' });
const whole = (id, name, symbolIdStr, fields) => ({ id, name, symbolIdStr, exclude_from_bom: 'False', fields: Object.fromEntries(Object.entries(fields).map(([k, v]) => [k, field(v)])) });

/** What the service holds; a test changes it as a colleague does. */
export const stock = () => ({
  categories: [{ id: '1', name: 'Resistors', description: 'All of them' }, { id: 'ic/2', name: 'Chips' }],
  parts: {
    101: ['1', whole('101', 'Resistor 10k', 'builtin:R', { footprint: 'R_0603_1608Metric', value: '10k', reference: 'R', 'Part number': 'EX-1', MPN: 'XR-10K', Tolerance: '1 %' })],
    102: ['1', whole('102', 'Resistor 1k', 'builtin:R', { footprint: 'R_0603_1608Metric', value: '1k', reference: 'R', 'Part number': 'EX-3', Status: 'obsolete' })],
    'a b': ['ic/2', whole('a b', 'Capacitor 1u', 'builtin:C', { value: '1u', reference: 'C' })],
  },
});

/** `options`: { token, broken: paths answered with an error, slow: ms, origin: who may ask from a web page }. */
export function serve(data, options = {}) {
  const seen = [];
  const answer = (path) => {
    if (path === '') return { categories: '', parts: '' };
    if (path === 'categories.json') return data.categories;
    const list = /^parts\/category\/(.+)\.json$/.exec(path), one = /^parts\/([^/]+)\.json$/.exec(path);
    if (list) return Object.values(data.parts).filter(([c]) => c === decodeURIComponent(list[1])).map(([, p]) => ({ id: p.id, name: p.name, description: '' }));
    return one ? data.parts[decodeURIComponent(one[1])]?.[1] : undefined;
  };
  const server = createServer((req, res) => {
    const reply = (status, body) => setTimeout(() => {
      res.writeHead(status, { 'content-type': 'application/json', ...(options.origin && { 'access-control-allow-origin': options.origin, 'access-control-allow-headers': 'authorization, accept' }) });
      res.end(body === undefined ? '' : JSON.stringify(body));
    }, options.slow || 0);
    if (req.method === 'OPTIONS') return reply(204);
    const path = req.url.replace(/^\/kicad-api\/v1\//, '');
    seen.push(path);
    if (path === req.url) return reply(404, {});
    if (options.token && req.headers.authorization !== `Token ${options.token}`) return reply(401, {});
    if (options.broken?.some((b) => path.startsWith(b))) return reply(options.status || 500, {});
    const found = answer(path);
    return found === undefined ? reply(404, {}) : reply(200, found);
  });
  return new Promise((resolve) => server.listen(options.port || 0, '127.0.0.1', () => resolve({
    address: `http://127.0.0.1:${server.address().port}/kicad-api`, seen, options, data,
    close: () => { server.closeAllConnections(); return new Promise((r) => server.close(r)); },
  })));
}

if (process.argv[1]?.endsWith('team-service.mjs')) {
  const { address } = await serve(stock(), { port: Number(process.argv[2]) || 5193, token: process.argv[3], origin: '*', slow: 150 });
  console.log(`${address}/v1`);
}
