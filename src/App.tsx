import { useEffect, useState } from "react";

import { Sidebar, type AppView } from "./components/Sidebar";
import { ToastContainer } from "./components/ToastContainer";
import { LibraryView } from "./features/library/LibraryView";
import { ReaderWindow } from "./features/reader";
import { SettingsView } from "./features/settings/SettingsView";
import { StatsView } from "./features/stats";
import { events, isReaderWindow } from "./lib/tauri";
import { useLibraryStore } from "./store/useLibraryStore";

function MainApp() {
  const [view, setView] = useState<AppView>("library");
  const bootstrap = useLibraryStore((s) => s.bootstrap);
  const handleSessionEvent = useLibraryStore((s) => s.handleSessionEvent);
  const handleRefreshProgress = useLibraryStore((s) => s.handleRefreshProgress);
  const handleSettingsUpdated = useLibraryStore((s) => s.handleSettingsUpdated);

  useEffect(() => {
    void bootstrap();

    let active = true;
    const unlisteners: Array<() => void> = [];

    void Promise.all([
      events.onSessionUpdated(handleSessionEvent),
      events.onRefreshProgress(handleRefreshProgress),
      events.onSettingsUpdated(handleSettingsUpdated),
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
  }, [bootstrap, handleSessionEvent, handleRefreshProgress, handleSettingsUpdated]);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-ink-950 text-washi-100">
      <Sidebar activeView={view} onSelectView={setView} />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {view === "library" ? (
          <LibraryView onOpenSettings={() => setView("settings")} />
        ) : view === "stats" ? (
          <StatsView />
        ) : (
          <SettingsView />
        )}
      </div>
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
