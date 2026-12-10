export type SearchPaletteItem = {
  key: string;
  title: string;
  subtitle: string;
  words: string[];
  pick: () => void;
};

export type SearchPaletteResult = { items: SearchPaletteItem[]; total: number; limited: boolean };

export function searchPalette(items: SearchPaletteItem[], query: string, limit = 100): SearchPaletteResult {
  const normalized = query.trim().toLocaleLowerCase();
  const matched = normalized ? items.filter(item => item.words.some(word => word.toLocaleLowerCase().includes(normalized))) : items;
  return { items: matched.slice(0, limit), total: matched.length, limited: matched.length > limit };
}
