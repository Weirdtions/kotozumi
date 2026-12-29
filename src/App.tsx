import { translate } from "./i18n";
import { lazy, Suspense, useEffect, useRef, useState } from "react";

import { Sidebar, type AppView } from "./components/Sidebar";
import { ToastContainer } from "./components/ToastContainer";
import { LibraryView } from "./features/library/LibraryView";

import { ReaderWindow } from "./features/reader";

import { BookOpen, Maximize2 } from "lucide-react";
import { api, expandLibrary, engine, engineMessage, events, isReaderWindow } from "./lib/tauri";
import { useLibraryStore } from "./store/useLibraryStore";

const OnboardingModal = lazy(async () => ({
  default: (await import("./features/onboarding/OnboardingModal")).OnboardingModal,
}));
const SettingsView = lazy(async () => ({
  default: (await import("./features/settings/SettingsView")).SettingsView,
}));
const StatsView = lazy(async () => ({ default: (await import("./features/stats")).StatsView }));

function MainApp() {
  const [view, setView] = useState<AppView>("library");
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [onboardingStep, setOnboardingStep] = useState(1);
  const autoPromptedRef = useRef(false);

  const bootstrapping = useLibraryStore((s) => s.bootstrapping);
  const onboardingCompleted = useLibraryStore((s) => s.settings.onboardingCompleted);
  const bootstrap = useLibraryStore((s) => s.bootstrap);
  const handleSessionEvent = useLibraryStore((s) => s.handleSessionEvent);
  const handleRefreshProgress = useLibraryStore((s) => s.handleRefreshProgress);
  const handleSettingsUpdated = useLibraryStore((s) => s.handleSettingsUpdated);
  const handleSyncStatusUpdated = useLibraryStore((s) => s.handleSyncStatusUpdated);

  const openOnboarding = (step = 1) => {
    setOnboardingStep(step);
    setOnboardingOpen(true);
  };

  useEffect(() => {
    void bootstrap();

    let active = true;
    const unlisteners: Array<() => void> = [];

    void Promise.all([
      engine.error((message) =>
        useLibraryStore.getState().pushToast({
          tone: "error",
          title: translate("onboarding.step2.title"),
          detail: engineMessage(message),
        }),
      ),
      events.onSessionUpdated(handleSessionEvent),
      events.onRefreshProgress(handleRefreshProgress),
      events.onSettingsUpdated(handleSettingsUpdated),
      events.onSyncStatusUpdated(handleSyncStatusUpdated),
      events.onOpenOnboarding(({ step }) => {
        setOnboardingStep(step || 1);
        setOnboardingOpen(true);
      }),
    ]).then((fns) => {
      if (!active) {
        for (const unlisten of fns) unlisten();
      } else {
        unlisteners.push(...fns);
      }
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [
    bootstrap,
    handleSessionEvent,
    handleRefreshProgress,
    handleSettingsUpdated,
    handleSyncStatusUpdated,
  ]);

  // First-run onboarding trigger when `onboardingCompleted === false`.
  useEffect(() => {
    if (!bootstrapping && !onboardingCompleted && !autoPromptedRef.current) {
      autoPromptedRef.current = true;
      setOnboardingStep(1);
      setOnboardingOpen(true);
    }
  }, [bootstrapping, onboardingCompleted]);

  return (
    <div className="koto-main flex h-screen w-screen overflow-hidden bg-ink-950 text-washi-100">
      <nav className="koto-rail">
        <strong className="text-xl text-amber-soft">言</strong>
        <button type="button" title={translate("rail.expand")} aria-label={translate("rail.expand")} onClick={() => void expandLibrary()}>
          <Maximize2 size={21} /><span>{translate("rail.expand")}</span>
        </button>
        <button type="button" title={translate("sidebar.openReader")} aria-label={translate("sidebar.openReader")} onClick={() => void api.openReaderWindow()}>
          <BookOpen size={21} /><span>{translate("sidebar.openReader")}</span>
        </button>
      </nav>
      <Sidebar activeView={view} onSelectView={setView} onOpenHelp={() => openOnboarding(1)} />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <Suspense fallback={null}>
          {view === "library" ? (
            <LibraryView onOpenSettings={() => setView("settings")} />
          ) : view === "stats" ? (
            <StatsView />
          ) : (
            <SettingsView onOpenOnboarding={() => openOnboarding(1)} />
          )}
        </Suspense>
      </div>
      {onboardingOpen && (
        <Suspense fallback={null}>
          <OnboardingModal
            open={onboardingOpen}
            initialStep={onboardingStep}
            onClose={() => setOnboardingOpen(false)}
          />
        </Suspense>
      )}
      <ToastContainer />
    </div>
  );
}

export function App() {
  if (isReaderWindow()) {
    return <ReaderWindow />;
  }
  return <MainApp />;
}

export default App;
