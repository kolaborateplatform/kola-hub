// Shortcut key labels follow the OS: Cmd on macOS, Ctrl elsewhere.

export function modKeyLabel(): string {
  const mac =
    typeof document !== "undefined"
      ? document.documentElement.classList.contains("os-mac")
      : typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");
  return mac ? "Cmd" : "Ctrl";
}

export function shortcutHint(key: string): string {
  return `${modKeyLabel()}+${key}`;
}
