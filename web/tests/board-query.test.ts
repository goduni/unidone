import { describe, expect, test } from "bun:test";
import {
  DEFAULT_BOARD_QUERY,
  boardReturnHref,
  buildBoardSearch,
  clearRememberedBoardSearches,
  parseBoardSearch,
  rememberBoardSearch,
  type BoardQueryState,
} from "../src/features/tasks";

describe("board URL query serialization", () => {
  test("returns default state for empty search", () => {
    expect(parseBoardSearch("")).toEqual(DEFAULT_BOARD_QUERY);
    expect(parseBoardSearch("?view=list")).toEqual(DEFAULT_BOARD_QUERY);
  });

  test("parses all valid filter, display, and sort parameters", () => {
    expect(
      parseBoardSearch(
        "?view=board&q=bug+fix&assignee=u1&priority=HIGH&label=lbl-2&deadline=1&sort=due&dir=DESC&hideEmpty=true",
      ),
    ).toEqual({
      assignee: "u1",
      priority: "high",
      label: "lbl-2",
      deadline: true,
      hideEmpty: true,
      query: "bug fix",
      sort: { field: "due", descending: true },
    });
  });

  test("supports priority=none, assignee=none, and standalone dir=desc", () => {
    expect(
      parseBoardSearch("?assignee=none&priority=none&dir=desc&deadline=true"),
    ).toEqual({
      assignee: "none",
      priority: "none",
      label: "",
      deadline: true,
      hideEmpty: false,
      query: "",
      sort: { field: "number", descending: true },
    });
  });

  test("safely ignores invalid enum, boolean, prototype, and whitespace values", () => {
    expect(
      parseBoardSearch(
        "?priority=critical&sort=__proto__&dir=sideways&deadline=maybe&hideEmpty=0&q=%20%20%20",
      ),
    ).toEqual(DEFAULT_BOARD_QUERY);
    expect(parseBoardSearch("?sort=constructor&dir=desc")).toEqual(
      DEFAULT_BOARD_QUERY,
    );
    expect(parseBoardSearch("?sort=toString&dir=desc")).toEqual(
      DEFAULT_BOARD_QUERY,
    );
    expect(parseBoardSearch("?sort=priority&dir=invalid")).toEqual({
      ...DEFAULT_BOARD_QUERY,
      sort: { field: "priority", descending: false },
    });
  });

  test("builds canonical search string, omits defaults, and preserves view and unrelated params", () => {
    const state: BoardQueryState = {
      assignee: "u1",
      priority: "high",
      label: "l1",
      deadline: true,
      hideEmpty: true,
      query: "  отчёт  ",
      sort: { field: "priority", descending: true },
    };
    const search = buildBoardSearch("?view=list&utm=share", state, "list");
    expect(search).toBe(
      "?view=list&utm=share&q=%D0%BE%D1%82%D1%87%D1%91%D1%82&assignee=u1&priority=high&label=l1&deadline=1&sort=priority&dir=desc&hideEmpty=1",
    );
    expect(parseBoardSearch(search)).toEqual({
      ...state,
      query: "отчёт",
    });

    // Resetting back to default state preserves view and unrelated params.
    expect(
      buildBoardSearch(search, DEFAULT_BOARD_QUERY, "board", {
        forceView: true,
      }),
    ).toBe("?view=board&utm=share");
    expect(
      buildBoardSearch("?priority=high", DEFAULT_BOARD_QUERY, "list"),
    ).toBe("");
    expect(
      buildBoardSearch(
        "?view=invalid&priority=high",
        DEFAULT_BOARD_QUERY,
        "list",
      ),
    ).toBe("?view=list");
  });

  test("omits sort/dir for default number ascending and emits both otherwise", () => {
    expect(buildBoardSearch("?view=list", DEFAULT_BOARD_QUERY, "list")).toBe(
      "?view=list",
    );
    expect(
      buildBoardSearch(
        "?view=list",
        { ...DEFAULT_BOARD_QUERY, sort: { field: "number", descending: true } },
        "list",
      ),
    ).toBe("?view=list&sort=number&dir=desc");
    expect(
      buildBoardSearch(
        "?view=list",
        { ...DEFAULT_BOARD_QUERY, sort: { field: "title", descending: false } },
        "list",
      ),
    ).toBe("?view=list&sort=title&dir=asc");
  });

  test("remembers return href per board and falls back to ?view=list", () => {
    clearRememberedBoardSearches();
    const project = "/spaces/s/projects/p";
    expect(boardReturnHref(project, "b1")).toBe(
      "/spaces/s/projects/p/boards/b1?view=list",
    );
    rememberBoardSearch(
      project + "/boards/b1/",
      "?view=board&priority=high&assignee=u1",
    );
    expect(boardReturnHref(project, "b1")).toBe(
      "/spaces/s/projects/p/boards/b1?view=board&priority=high&assignee=u1",
    );
    expect(boardReturnHref(project, "b2")).toBe(
      "/spaces/s/projects/p/boards/b2?view=list",
    );
    rememberBoardSearch(project + "/boards/b1", "");
    expect(boardReturnHref(project, "b1")).toBe(
      "/spaces/s/projects/p/boards/b1?view=list",
    );
  });
});
