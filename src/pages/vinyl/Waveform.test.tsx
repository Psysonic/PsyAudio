import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { barPeaks, Waveform, xOf } from "./Waveform";

describe("the waveform", () => {
  it("a bar shows the loudest peak of its stretch", () => {
    expect(barPeaks([0, 255, 0, 51], 1, 0, 4, 2)).toEqual([1, 0.2]);
    expect(xOf(15, 10, 20)).toBe(0.5);
  });

  it("an interrupted drag ends and does not move the mark any further", () => {
    const on = vi.fn();
    const { container } = render(
      <Waveform peaks={[]} step={0.02} from={0} to={10} onPointer={on} />,
    );
    const box = container.querySelector(".waveform") as HTMLElement;
    fireEvent.pointerDown(box, { button: 0, clientX: 0 });
    fireEvent.pointerCancel(box, { clientX: 0 });
    fireEvent.pointerMove(box, { clientX: 5 });
    expect(on.mock.calls.map((c) => c[1])).toEqual(["down", "up"]);
  });
});
