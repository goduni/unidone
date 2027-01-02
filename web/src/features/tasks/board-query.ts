import { PRIORITIES, type TaskPriority } from "../../shared/labels";
import { isSortField, type ListSort } from "./list-sort";

export type BoardViewMode = "list" | "board" | "calendar";

export type BoardQueryState = {
  assignee: string;
  priority: "" | TaskPriority;
  label: string;
  deadline: boolean;
  hideEmpty: boolean;
  query: string;
  sort: ListSort;
};

export const DEFAULT_SORT: ListSort = { field: "number", descending: false };

export const DEFAULT_BOARD_QUERY: BoardQueryState = {
  assignee: "",
  priority: "",
  label: "",
  deadline: false,
  hideEmpty: false,
  query: "",
  sort: DEFAULT_SORT,
};

const MANAGED_KEYS = new Set([
  "view",
  "assignee",
  "priority",
  "label",
  "deadline",
  "q",
  "sort",
  "dir",
  "hideEmpty",
]);

const VALID_PRIORITIES = new Set<string>(PRIORITIES.map((item) => item.value));
const VALID_VIEWS = new Set<BoardViewMode>(["list", "board", "calendar"]);
const STORAGE_PREFIX = "unidone_board_query:";
const rememberedBoardSearches = new Map<string, string>();
let externalVersion = 0;
let lastKnownHref = "";
const popstateListeners = new Set<() => void>();

function syncExternalHref(): number {
  if (typeof location === "undefined") return 0;
  const href = location.pathname + location.search;
  if (lastKnownHref && href !== lastKnownHref) {
    externalVersion += 1;
  }
  lastKnownHref = href;
  return externalVersion;
}

function handlePopState() {
  syncExternalHref();
  for (const listener of popstateListeners) {
    listener();
  }
}

export function subscribePopstate(listener: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  if (popstateListeners.size === 0) {
    window.addEventListener("popstate", handlePopState);
  }
  popstateListeners.add(listener);
  return () => {
    popstateListeners.delete(listener);
    if (popstateListeners.size === 0) {
      window.removeEventListener("popstate", handlePopState);
    }
  };
}

export function getBoardLocationVersion(): number {
  return syncExternalHref();
}

export function replaceBoardSearch(
  boardPath: string,
  nextSearch: string,
): void {
  if (
    typeof window === "undefined" ||
    !isBoardPathname(location.pathname, boardPath)
  ) {
    return;
  }
  if (nextSearch !== location.search) {
    history.replaceState(
      history.state,
      "",
      location.pathname + nextSearch + location.hash,
    );
  }
  lastKnownHref = location.pathname + location.search;
  rememberBoardSearch(boardPath, nextSearch);
}

function parseBoolParam(value: string | null): boolean {
  if (!value) return false;
  const normalized = value.trim().toLowerCase();
  return normalized === "1" || normalized === "true";
}

function parsePriorityParam(value: string | null): "" | TaskPriority {
  if (!value) return "";
  const normalized = value.trim().toLowerCase();
  return VALID_PRIORITIES.has(normalized) ? (normalized as TaskPriority) : "";
}

function parseSortParam(params: URLSearchParams): ListSort {
  const rawSort = params.get("sort");
  const rawDir = params.get("dir")?.trim().toLowerCase() ?? "";
  if (rawSort === null || rawSort.trim() === "") {
    return rawDir === "desc"
      ? { field: "number", descending: true }
      : { ...DEFAULT_SORT };
  }
  const normalizedSort = rawSort.trim().toLowerCase();
  if (!isSortField(normalizedSort)) {
    return { ...DEFAULT_SORT };
  }
  return {
    field: normalizedSort,
    descending: rawDir === "desc",
  };
}

export function parseBoardSearch(search: string): BoardQueryState {
  const params = new URLSearchParams(search);
  const rawQuery = params.get("q") ?? "";
  return {
    assignee: params.get("assignee")?.trim() ?? "",
    priority: parsePriorityParam(params.get("priority")),
    label: params.get("label")?.trim() ?? "",
    deadline: parseBoolParam(params.get("deadline")),
    hideEmpty: parseBoolParam(params.get("hideEmpty")),
    query: rawQuery.trim(),
    sort: parseSortParam(params),
  };
}

export function buildBoardSearch(
  currentSearch: string,
  state: BoardQueryState,
  view: BoardViewMode,
  options?: { forceView?: boolean },
): string {
  const existing = new URLSearchParams(currentSearch);
  const next = new URLSearchParams();
  const shouldIncludeView =
    Boolean(options?.forceView) || existing.has("view") || view !== "list";
  if (shouldIncludeView && VALID_VIEWS.has(view)) {
    next.set("view", view);
  }
  for (const [key, value] of existing.entries()) {
    if (!MANAGED_KEYS.has(key)) {
      next.append(key, value);
    }
  }
  const trimmedQuery = state.query.trim();
  if (trimmedQuery) next.set("q", trimmedQuery);
  if (state.assignee) next.set("assignee", state.assignee);
  if (state.priority) next.set("priority", state.priority);
  if (state.label) next.set("label", state.label);
  if (state.deadline) next.set("deadline", "1");
  if (state.sort.field !== DEFAULT_SORT.field || state.sort.descending) {
    next.set("sort", state.sort.field);
    next.set("dir", state.sort.descending ? "desc" : "asc");
  }
  if (state.hideEmpty) next.set("hideEmpty", "1");
  const serialized = next.toString();
  return serialized ? "?" + serialized : "";
}

export function sameBoardQuery(
  left: BoardQueryState,
  right: BoardQueryState,
): boolean {
  return (
    left.assignee === right.assignee &&
    left.priority === right.priority &&
    left.label === right.label &&
    left.deadline === right.deadline &&
    left.hideEmpty === right.hideEmpty &&
    left.query === right.query &&
    left.sort.field === right.sort.field &&
    left.sort.descending === right.sort.descending
  );
}

export function isBoardPathname(pathname: string, boardPath: string): boolean {
  return (
    pathname.replace(/\/+$/, "").toLowerCase() ===
    boardPath.replace(/\/+$/, "").toLowerCase()
  );
}

function storageKey(boardPath: string): string {
  return STORAGE_PREFIX + boardPath.replace(/\/+$/, "").toLowerCase();
}

export function rememberBoardSearch(boardPath: string, search: string): void {
  const key = storageKey(boardPath);
  const normalized = search.startsWith("?") ? search : "";
  rememberedBoardSearches.set(key, normalized);
  if (typeof sessionStorage === "undefined") return;
  try {
    if (normalized) sessionStorage.setItem(key, normalized);
    else sessionStorage.removeItem(key);
  } catch {
    /* Ignore storage quota or privacy restrictions. */
  }
}

export function readRememberedBoardSearch(boardPath: string): string | null {
  const key = storageKey(boardPath);
  if (rememberedBoardSearches.has(key)) {
    return rememberedBoardSearches.get(key) ?? null;
  }
  if (typeof sessionStorage === "undefined") return null;
  try {
    const stored = sessionStorage.getItem(key);
    if (stored && stored.startsWith("?") && !/[\r\n]/.test(stored)) {
      return stored;
    }
  } catch {
    /* Ignore storage access errors. */
  }
  return null;
}

export function clearRememberedBoardSearches(): void {
  rememberedBoardSearches.clear();
  if (typeof sessionStorage === "undefined") return;
  try {
    for (let i = sessionStorage.length - 1; i >= 0; i--) {
      const key = sessionStorage.key(i);
      if (key?.startsWith(STORAGE_PREFIX)) {
        sessionStorage.removeItem(key);
      }
    }
  } catch {
    /* Ignore storage access errors. */
  }
}

export function boardReturnHref(project: string, boardId: string): string {
  const boardPath = project + "/boards/" + boardId;
  const saved = readRememberedBoardSearch(boardPath);
  return boardPath + (saved || "?view=list");
}
