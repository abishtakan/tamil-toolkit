/** A new service worker must never reload a tab until its user agrees. */
export function createUpdateController(reload: () => void) {
  let pending = false;
  let accepted = false;
  let activated = false;
  let apply: (() => void) | null = null;
  const listeners = new Set<() => void>();
  const setPending = (value: boolean) => {
    pending = value;
    listeners.forEach((listener) => listener());
  };

  return {
    /** A new worker is waiting; `activate` tells it to take over. */
    needRefresh(activate: () => void) {
      apply = activate;
      setPending(true);
    },
    /** The new worker controls this tab, possibly because another tab accepted it. */
    controlled() {
      activated = true;
      if (accepted) reload();
      else setPending(true);
    },
    accept() {
      accepted = true;
      if (activated || !apply) reload();
      else apply();
    },
    dismiss: () => setPending(false),
    isPending: () => pending,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}
