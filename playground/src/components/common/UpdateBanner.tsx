import { useSyncExternalStore } from "react";
import { appUpdates } from "../../pwa";
import { useLanguage } from "../../lib/i18n";
import { Button } from "../ui/button";

export function UpdateBanner() {
  const { t } = useLanguage();
  const pending = useSyncExternalStore(appUpdates.subscribe, appUpdates.isPending, () => false);
  return (
    <div role="status">
      {pending && (
        <div className="fixed bottom-20 right-3 left-3 md:left-auto md:bottom-4 md:max-w-sm z-50 rounded-xl border border-[var(--border-line)] bg-[var(--bg-surface)] p-4 shadow-lg space-y-3">
          <p className="text-sm">{t.shell.updateAvailable}</p>
          <div className="flex gap-2">
            <Button size="sm" onClick={appUpdates.accept}>{t.shell.reloadNow}</Button>
            <Button size="sm" variant="outline" onClick={appUpdates.dismiss}>{t.shell.later}</Button>
          </div>
        </div>
      )}
    </div>
  );
}
