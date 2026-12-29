import { fireEvent, render, screen } from "@testing-library/react";
import App from "./App";

describe("App", () => {
  it("renders all five architecture sections and switches views", () => {
    render(<App />);

    for (const label of [
      "Overview",
      "Storage",
      "Snapshots",
      "Integrity",
      "Cluster",
    ]) {
      expect(screen.getByRole("button", { name: label })).toBeInTheDocument();
    }

    expect(
      screen.getByRole("heading", { name: "No Vault node connected" }),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Integrity" }));
    expect(
      screen.getByRole("heading", { level: 2, name: "Integrity" }),
    ).toBeInTheDocument();
  });
});
