import { describe, expect, spyOn, test } from "bun:test";
import {
  getCalendarFeed,
  issueCalendarFeed,
  resolveCalendarFeedUrl,
  revokeCalendarFeed,
  updateCalendarFeed,
} from "../src/features/connections";

describe("calendar feed API helpers", () => {
  test("resolveCalendarFeedUrl prefers server url and falls back to browser origin", () => {
    expect(
      resolveCalendarFeedUrl(
        {
          path: "/api/calendar/ics_abc.ics",
          url: "https://tasks.example.org/api/calendar/ics_abc.ics",
        },
        "http://localhost:5173",
      ),
    ).toBe("https://tasks.example.org/api/calendar/ics_abc.ics");

    expect(
      resolveCalendarFeedUrl(
        {
          path: "/api/calendar/ics_abc.ics",
          url: null,
        },
        "https://app.local/",
      ),
    ).toBe("https://app.local/api/calendar/ics_abc.ics");
  });

  test("getCalendarFeed, issueCalendarFeed, updateCalendarFeed, and revokeCalendarFeed decode responses", async () => {
    const id = crypto.randomUUID();
    const createdAt = "2027-01-02T05:00:00Z";
    const status = {
      id,
      scope: "mine" as const,
      include_reminders: true,
      created_at: createdAt,
    };
    const mock = spyOn(globalThis, "fetch");
    try {
      mock.mockResolvedValueOnce(Response.json({ feed: null }));
      expect(
        await getCalendarFeed("acc-1", new AbortController().signal),
      ).toBeNull();

      mock.mockResolvedValueOnce(
        Response.json({
          feed: status,
          token: "ics_secret",
          path: "/api/calendar/ics_secret.ics",
          url: null,
        }),
      );
      const issued = await issueCalendarFeed("acc-1", {
        scope: "mine",
        include_reminders: true,
      });
      expect(issued.feed).toEqual(status);
      expect(issued.path).toBe("/api/calendar/ics_secret.ics");

      const updatedStatus = {
        ...status,
        scope: "all" as const,
        include_reminders: false,
      };
      mock.mockResolvedValueOnce(Response.json({ feed: updatedStatus }));
      expect(
        await updateCalendarFeed("acc-1", {
          scope: "all",
          include_reminders: false,
        }),
      ).toEqual(updatedStatus);

      mock.mockResolvedValueOnce(new Response(null, { status: 204 }));
      await revokeCalendarFeed("acc-1");
    } finally {
      mock.mockRestore();
    }
  });
});
