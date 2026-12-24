import { registerSW } from 'virtual:pwa-register';
import { createUpdateController } from './lib/update-controller';

export const appUpdates = createUpdateController(() => window.location.reload());

export function registerPwa() {
  if (typeof window === 'undefined' || !('serviceWorker' in navigator)) return;

  if (import.meta.env.DEV) {
    navigator.serviceWorker
      .getRegistrations()
      .then((registrations) => Promise.all(registrations.map((reg) => reg.unregister())))
      .catch(() => {});
    return;
  }

  const updateSW = registerSW({
    immediate: true,
    onNeedRefresh() {
      appUpdates.needRefresh(() => void updateSW(true));
    },
    onNeedReload() {
      appUpdates.controlled();
    },
    onRegisteredSW(_swUrl, registration) {
      if (registration) {
        setInterval(() => {
          registration.update().catch(() => {});
        }, 60 * 60 * 1000);
      }
    },
    onRegisterError(error) {
      console.warn('PWA service worker registration note:', error);
    }
  });
}
