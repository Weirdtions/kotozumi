import { useEffect, useRef, useState } from "react";

import { Sidebar, type AppView } from "./components/Sidebar";
import { ToastContainer } from "./components/ToastContainer";
import { LibraryView } from "./features/library/LibraryView";
import { OnboardingModal } from "./features/onboarding/OnboardingModal";
import { ReaderWindow } from "./features/reader";
import { SettingsView } from "./features/settings/SettingsView";
import { StatsView } from "./features/stats";
import { events, isReaderWindow } from "./lib/tauri";
import { useLibraryStore } from "./store/useLibraryStore";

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
    <div className="flex h-screen w-screen overflow-hidden bg-ink-950 text-washi-100">
      <Sidebar
        activeView={view}
        onSelectView={setView}
        onOpenHelp={() => openOnboarding(1)}
      />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {view === "library" ? (
          <LibraryView onOpenSettings={() => setView("settings")} />
        ) : view === "stats" ? (
          <StatsView />
        ) : (
          <SettingsView onOpenOnboarding={() => openOnboarding(1)} />
        )}
      </div>
      <OnboardingModal
        open={onboardingOpen}
        initialStep={onboardingStep}
        onClose={() => setOnboardingOpen(false)}
      />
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
