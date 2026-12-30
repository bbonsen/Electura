// The real core for tests, or null before "npm run wasm" has been run.
import { existsSync, readFileSync } from 'node:fs';
import { initCore } from '../src/core.js';

const file = new URL('../core/electura.wasm', import.meta.url);
export const haveCore = existsSync(file);
export const loadCore = () => initCore(readFileSync(file));
export const skip = haveCore ? false : 'ui/core/electura.wasm is not built (npm run wasm)';
