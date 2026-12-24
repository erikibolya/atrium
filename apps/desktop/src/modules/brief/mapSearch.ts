import * as React from "react";

/** Keep native button semantics (Tab, Enter and Space); arrows are shortcuts. */
export function useMapSearch(open: boolean, setOpen: (open: boolean) => void) {
  const search = React.useRef<HTMLInputElement>(null);
  const results = React.useRef<HTMLElement>(null);
  const focusFirst = React.useRef(false);
  React.useLayoutEffect(() => {
    if (open && focusFirst.current) results.current?.querySelector("button")?.focus();
    focusFirst.current = false;
  }, [open]);

  function onKeyDown(event: React.KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing) return;
    if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      search.current?.focus();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const down = event.key === "ArrowDown";
    if (!open) {
      if (down && search.current?.value.trim()) {
        event.preventDefault();
        focusFirst.current = true;
        setOpen(true);
      }
      return;
    }
    const buttons = Array.from(results.current?.querySelectorAll("button") ?? []);
    const current = buttons.findIndex(button => button === event.target);
    event.preventDefault();
    if (down) buttons[current + 1]?.focus();
    else (buttons[current - 1] ?? search.current)?.focus();
  }
  return { search, results, onKeyDown };
}
