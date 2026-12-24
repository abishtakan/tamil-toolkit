import { Component, type ReactNode } from "react";
import { useLanguage } from "../../lib/i18n";

function CrashNotice() {
  const { t } = useLanguage();
  return (
    <div role="alert" className="rounded-xl border border-red-500/40 bg-red-500/10 p-5 space-y-3">
      <h2 className="font-semibold">{t.shell.crashTitle}</h2>
      <p className="text-sm">{t.shell.crashBody}</p>
      <button type="button" onClick={() => window.location.reload()} className="underline font-semibold text-sm cursor-pointer">
        {t.shell.reloadNow}
      </button>
    </div>
  );
}

/** Keeps one failed tool (render error, missing lazy chunk) from blanking the app. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    return this.state.failed ? <CrashNotice /> : this.props.children;
  }
}
