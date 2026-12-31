import * as React from "react";
import { useOpsI18n } from "../../../lib/i18n";
import type { OpsLogEntry } from "../../../lib/types";

const ROW_HEIGHT = 40;
const OVERSCAN = 4;

function Spacer({ count }: { count: number }) {
  if (!count) return null;
  return (
    <tr aria-hidden="true">
      <td colSpan={5} style={{ height: count * ROW_HEIGHT, padding: 0, border: 0 }} />
    </tr>
  );
}

export function LogWindow({ items, children }: {
  items: OpsLogEntry[];
  children: (entry: OpsLogEntry) => React.ReactNode;
}) {
  const { t } = useOpsI18n();
  const region = React.useRef<HTMLDivElement>(null);
  const header = React.useRef<HTMLTableSectionElement>(null);
  const pendingFocus = React.useRef<number | null>(null);
  const previousCount = React.useRef(items.length);
  const [first, setFirst] = React.useState(0);
  const [visible, setVisible] = React.useState(12);
  const start = Math.max(0, first - OVERSCAN);
  const end = Math.min(items.length, first + visible + OVERSCAN + 1);

  React.useLayoutEffect(() => {
    const node = region.current!;
    const measure = () => {
      const height = node.clientHeight - header.current!.offsetHeight;
      if (height > 0) setVisible(Math.max(1, Math.floor(height / ROW_HEIGHT)));
    };
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    measure();
    return () => observer.disconnect();
  }, []);

  React.useLayoutEffect(() => {
    const previous = previousCount.current;
    previousCount.current = items.length;
    // A pending request may have disabled (or removed) the load button.
    // Leave focus alone if the user moved to a filter or opened a detail.
    const active = document.activeElement;
    if (items.length > previous && (active === document.body || active?.matches("[data-log-load-more]"))) {
      const next = Math.min(previous, Math.max(0, items.length - visible));
      region.current!.scrollTop = next * ROW_HEIGHT;
      pendingFocus.current = previous;
      if (next !== first) {
        setFirst(next);
        return;
      }
    }
    if (pendingFocus.current === null) return;
    region.current?.querySelector<HTMLButtonElement>(`[data-index="${pendingFocus.current}"] button`)?.focus();
    pendingFocus.current = null;
  });

  const navigate = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
    const row = (event.target as HTMLElement).closest("tr");
    const index = row ? Number(row.dataset.index) : first;
    let target: number;
    switch (event.key) {
      case "Home": target = 0; break;
      case "End": target = items.length - 1; break;
      case "ArrowUp": target = index - 1; break;
      case "ArrowDown": target = row ? index + 1 : first; break;
      case "PageUp": target = index - visible; break;
      case "PageDown": target = index + visible; break;
      default: return;
    }
    event.preventDefault();
    target = Math.max(0, Math.min(target, items.length - 1));
    const next = Math.max(target - visible + 1, Math.min(first, target));
    const node = event.currentTarget;
    node.scrollTop = next * ROW_HEIGHT;
    if (next === first) {
      node.querySelector<HTMLButtonElement>(`[data-index="${target}"] button`)?.focus();
    } else {
      pendingFocus.current = target;
      setFirst(next);
    }
  };

  return (
    <div
      role="region"
      aria-label={t("logs.title")}
      tabIndex={0}
      ref={region}
      onKeyDown={navigate}
      onFocus={({ target }) => {
        if (target instanceof HTMLButtonElement) {
          target.scrollIntoView({ block: "nearest", inline: "nearest" });
        }
      }}
      onScroll={({ currentTarget }) => {
        const next = Math.floor(currentTarget.scrollTop / ROW_HEIGHT);
        const active = document.activeElement?.closest("tr");
        if (active && currentTarget.contains(active)) {
          const index = Number((active as HTMLTableRowElement).dataset.index);
          if (index < next - OVERSCAN || index > next + visible + OVERSCAN) {
            currentTarget.focus({ preventScroll: true });
          }
        }
        setFirst(next);
      }}
      className="min-h-0 flex-1 overflow-auto scroll-pt-9 [overflow-anchor:none] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-ring"
    >
      <table data-slot="ops-table" aria-label={t("logs.title")} aria-rowcount={items.length + 1}
        className="min-w-[55rem] table-fixed">
        <thead ref={header}>
          <tr aria-rowindex={1}>
            <th className="w-48">{t("logs.time")}</th>
            <th className="w-28">{t("logs.level")}</th>
            <th className="w-40">{t("logs.target")}</th>
            <th>{t("logs.message")}</th>
            <th className="w-44">{t("logs.requestId")}</th>
          </tr>
        </thead>
        <tbody>
          <Spacer count={start} />
          {items.slice(start, end).map((entry, offset) => (
            <tr key={entry.seq} data-level={entry.level} data-index={start + offset}
              aria-rowindex={start + offset + 2} style={{ height: ROW_HEIGHT }}>
              {children(entry)}
            </tr>
          ))}
          <Spacer count={items.length - end} />
        </tbody>
      </table>
    </div>
  );
}
