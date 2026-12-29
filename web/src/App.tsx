import { useState } from "react";
import { Layout, type NavSection, type SectionId } from "./components/Layout";

const SECTIONS: readonly NavSection[] = [
  {
    id: "overview",
    label: "Overview",
    description: "Cluster health, capacity, deduplication, and recent activity.",
  },
  {
    id: "storage",
    label: "Storage",
    description: "Object inventory, backend distribution, and replica placement.",
  },
  {
    id: "snapshots",
    label: "Snapshots",
    description: "Snapshot history, relationships, creation, and restoration.",
  },
  {
    id: "integrity",
    label: "Integrity",
    description: "Verification results, corruption detection, and repairs.",
  },
  {
    id: "cluster",
    label: "Cluster",
    description: "Node membership, availability, replication, and rebalancing.",
  },
];

export default function App() {
  const [activeSection, setActiveSection] = useState<SectionId>("overview");
  const current =
    SECTIONS.find((section) => section.id === activeSection) ?? SECTIONS[0];

  return (
    <Layout
      sections={SECTIONS}
      activeSection={activeSection}
      onSelectSection={setActiveSection}
    >
      <section className="max-w-2xl rounded-lg border border-slate-800 bg-slate-900/50 p-6">
        <h3 className="text-base font-medium text-white">
          No Vault node connected
        </h3>
        <p className="mt-2 text-sm leading-relaxed text-slate-400">
          The <span className="font-medium text-slate-200">{current.label}</span>{" "}
          view is ready, but no live Vault API endpoint is configured yet.
          Backend gRPC services are introduced across subsequent phases; no
          placeholder or mock data is displayed.
        </p>
        <div className="mt-4 rounded-md border border-slate-800 bg-slate-950/70 px-4 py-3 font-mono text-xs text-slate-300">
          vault-cli health --endpoint http://127.0.0.1:50051
        </div>
      </section>
    </Layout>
  );
}
