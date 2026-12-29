import type { ReactNode } from "react";

export type SectionId =
  | "overview"
  | "storage"
  | "snapshots"
  | "integrity"
  | "cluster";

export interface NavSection {
  id: SectionId;
  label: string;
  description: string;
}

interface LayoutProps {
  sections: readonly NavSection[];
  activeSection: SectionId;
  onSelectSection: (id: SectionId) => void;
  children: ReactNode;
}

export function Layout({
  sections,
  activeSection,
  onSelectSection,
  children,
}: LayoutProps) {
  const current = sections.find((s) => s.id === activeSection) ?? sections[0];

  return (
    <div className="flex min-h-screen bg-slate-950 text-slate-100">
      <aside className="flex w-60 shrink-0 flex-col border-r border-slate-800 bg-slate-900/60">
        <div className="border-b border-slate-800 px-5 py-4">
          <h1 className="text-lg font-semibold tracking-tight text-white">
            Vault
          </h1>
          <p className="mt-0.5 text-xs text-slate-400">
            Content-Addressable Storage
          </p>
        </div>

        <nav aria-label="Primary" className="flex-1 space-y-1 p-3">
          {sections.map((section) => {
            const isActive = section.id === activeSection;
            return (
              <button
                key={section.id}
                type="button"
                aria-current={isActive ? "page" : undefined}
                onClick={() => onSelectSection(section.id)}
                className={`w-full rounded-md px-3 py-2 text-left text-sm font-medium transition-colors ${
                  isActive
                    ? "bg-sky-500/15 text-sky-300 ring-1 ring-inset ring-sky-500/30"
                    : "text-slate-300 hover:bg-slate-800 hover:text-white"
                }`}
              >
                {section.label}
              </button>
            );
          })}
        </nav>

        <div className="border-t border-slate-800 px-5 py-3 text-xs text-slate-400">
          Status:{" "}
          <span className="font-medium text-amber-300">Not connected</span>
        </div>
      </aside>

      <div className="flex flex-1 flex-col">
        <header className="border-b border-slate-800 px-8 py-5">
          <h2 className="text-xl font-semibold text-white">{current.label}</h2>
          <p className="mt-1 text-sm text-slate-400">{current.description}</p>
        </header>

        <main className="flex-1 p-8">{children}</main>
      </div>
    </div>
  );
}
