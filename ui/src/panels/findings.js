// How a check sums up what it found.

const count = (n, one) => (n ? `${n} ${one}${n === 1 ? '' : 's'}` : null);

/** '2 errors, 1 warning', or '' when there is nothing. */
export const countFindings = ({ errors, warnings }) => [count(errors, 'error'), count(warnings, 'warning')].filter(Boolean).join(', ');
