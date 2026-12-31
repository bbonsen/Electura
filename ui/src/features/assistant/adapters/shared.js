// What the adapters have in common.

/** The turn's reply as this model gave it, or null when another one did. */
export const own = (turn, from) => (turn.raw && turn.from === from ? turn.raw : null);

/** The arguments of a call, which should be a JSON object. */
export function readArgs(text) {
  if (text && typeof text === 'object') return { args: text };
  try {
    const args = JSON.parse(text || '{}');
    if (args && typeof args === 'object' && !Array.isArray(args)) return { args };
  } catch { /* said below */ }
  return { args: {}, error: 'The arguments are not a JSON object.' };
}
