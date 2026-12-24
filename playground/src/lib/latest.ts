/**
 * Each call starts a new request and returns a check that stays true only until
 * the next one starts, so a slow response cannot overwrite a newer one.
 */
export function createLatestGuard(): () => () => boolean {
  let current = 0;
  return () => {
    const mine = ++current;
    return () => mine === current;
  };
}
