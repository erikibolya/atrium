import * as React from "react";
import { themeToCssVariables, type Theme } from "@atrium/tokens";
import { Check, Monitor, Palette } from "lucide-react";
import { cn } from "../lib/cn";
import { getThemeOptions, SYSTEM_THEME_PREFERENCE, useTheme, type ThemeOption } from "../lib/theme";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "./dropdown-menu";

function ThemeSwatch({ theme }: { theme: Theme }) {
  const vars = themeToCssVariables(theme);
  return (
    <span
      aria-hidden="true"
      className="inline-flex h-4 w-4 shrink-0 overflow-hidden rounded-sm border"
      style={{
        borderColor: vars["--atrium-border-strong"],
        backgroundColor: vars["--atrium-bg-window"],
      }}
    >
      <span
        className="h-full w-1.5"
        style={{ backgroundColor: vars["--atrium-brand"] }}
      />
      <span
        className="h-full w-1.5"
        style={{ backgroundColor: vars["--atrium-bg-panel-raised"] }}
      />
    </span>
  );
}

function optionSwatch(option: ThemeOption, currentTheme: Theme): React.ReactNode {
  if (option.isSystem) {
    return <Monitor className="size-3.5 text-secondary" aria-hidden="true" />;
  }
  return option.theme ? <ThemeSwatch theme={option.theme} /> : <ThemeSwatch theme={currentTheme} />;
}

export interface ThemePickerProps {
  /** Include the System-follow option (default true). */
  includeSystem?: boolean;
  showLabel?: boolean;
  align?: "start" | "center" | "end";
  className?: string;
  /** Optional label prefix for the trigger; defaults to "Theme". */
  triggerLabel?: string;
}

/**
 * Theme picker primitive: lists System-follow, built-in Atrium themes and any
 * custom themes registered on the nearest ThemeProvider.
 */
export function ThemePicker({
  includeSystem = true,
  showLabel = true,
  align = "end",
  className,
  triggerLabel = "Theme",
}: ThemePickerProps) {
  const { preference, setPreference, builtInThemes, customThemes, theme } = useTheme();
  const options = React.useMemo(
    () => getThemeOptions(builtInThemes, customThemes, includeSystem),
    [builtInThemes, customThemes, includeSystem],
  );
  const currentOption = options.find((option) => option.id === preference);
  const currentLabel =
    preference === SYSTEM_THEME_PREFERENCE
      ? `System (${theme.name})`
      : (currentOption?.name ?? theme.name);
  const builtInOptions = options.filter(
    (option) => !option.isSystem && option.theme && builtInThemes.some((item) => item.id === option.id),
  );
  const customOptions = options.filter(
    (option) => !option.isSystem && customThemes.some((item) => item.id === option.id),
  );
  const systemOption = options.find((option) => option.isSystem);

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          data-slot="theme-picker-trigger"
          aria-label={`${triggerLabel}: ${currentLabel}`}
          className={cn(
            "inline-flex h-7 max-w-56 shrink-0 items-center gap-1.5 rounded-sm border border-default bg-panel-raised px-2 text-xs text-primary transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring focus-visible:ring-offset-1 focus-visible:ring-offset-toolbar",
            className,
          )}
        >
          <Palette className="size-3.5 shrink-0 text-brand" aria-hidden="true" />
          {showLabel ? (
            <span className="truncate" data-slot="theme-picker-label">
              {currentLabel}
            </span>
          ) : null}
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align={align} className="w-64">
        <DropdownMenuLabel>Appearance</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={preference} onValueChange={setPreference}>
          {systemOption ? (
            <DropdownMenuRadioItem value={systemOption.id} data-theme-option="system">
              <span className="flex items-center">{optionSwatch(systemOption, theme)}</span>
              <span className="min-w-0 flex-1">
                <span className="block text-xs font-medium text-primary">System</span>
                <span className="block truncate text-[10px] text-muted">
                  Follow OS light / dark
                </span>
              </span>
              {preference === systemOption.id ? (
                <Check className="ml-auto size-3 text-brand" aria-hidden="true" />
              ) : null}
            </DropdownMenuRadioItem>
          ) : null}
          {systemOption ? <DropdownMenuSeparator /> : null}
          <DropdownMenuLabel>Built-in themes</DropdownMenuLabel>
          {builtInOptions.map((option) => (
            <DropdownMenuRadioItem
              key={option.id}
              value={option.id}
              data-theme-option={option.id}
            >
              {optionSwatch(option, theme)}
              <span className="min-w-0 flex-1">
                <span className="block text-xs font-medium text-primary">{option.name}</span>
                {option.description ? (
                  <span className="block truncate text-[10px] text-muted">
                    {option.description}
                  </span>
                ) : null}
              </span>
            </DropdownMenuRadioItem>
          ))}
          {customOptions.length > 0 ? (
            <>
              <DropdownMenuSeparator />
              <DropdownMenuLabel>Custom themes</DropdownMenuLabel>
              {customOptions.map((option) => (
                <DropdownMenuRadioItem
                  key={option.id}
                  value={option.id}
                  data-theme-option={option.id}
                >
                  {optionSwatch(option, theme)}
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-xs font-medium text-primary">
                      {option.name}
                    </span>
                  </span>
                </DropdownMenuRadioItem>
              ))}
            </>
          ) : null}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
