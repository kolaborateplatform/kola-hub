export interface SearchableCommand {
  label: string;
  area?: string;
  keywords?: string;
}

function queryWords(query: string): string[] {
  return query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((word) => word.length > 0);
}

/** Matches when every typed word appears in the command label, area name or keywords. */
export function matchesCommand(command: SearchableCommand, query: string): boolean {
  const words = queryWords(query);
  if (words.length === 0) return true;
  const haystack = [command.label, command.area ?? "", command.keywords ?? ""]
    .join(" ")
    .toLowerCase();
  return words.every((word) => haystack.includes(word));
}

export function filterCommands<T extends SearchableCommand>(
  commands: readonly T[],
  query: string,
): T[] {
  const words = queryWords(query);
  if (words.length === 0) return [...commands];
  return commands.filter((command) => matchesCommand(command, query));
}
