import { useState } from "react";
import { useTr } from "../../shared/i18n";
import { useRead } from "../../shared/read";
import { Icon } from "../../shared/ui";
import { fetchAnnouncement } from "./api";

const DISMISSED_KEY = "unidone_dismissed_banner_v";

export function isSafeBannerUrl(url: string | null): url is string {
  return Boolean(url && /^https?:\/\//i.test(url.trim()));
}

function readDismissedVersion(): number {
  try {
    const raw = localStorage.getItem(DISMISSED_KEY);
    const parsed = raw ? Number(raw) : 0;
    return Number.isFinite(parsed) ? parsed : 0;
  } catch {
    return 0;
  }
}

export function AnnouncementBar({ revision = 0 }: { revision?: number }) {
  const { tr } = useTr();
  const [dismissed, setDismissed] = useState(readDismissedVersion);
  const data = useRead(
    "server:announcement",
    (signal) => fetchAnnouncement(signal).catch(() => null),
    true,
    revision,
  );

  if (data.state.status !== "ready" || !data.state.value) return null;
  const banner = data.state.value;
  if (banner.version <= dismissed) return null;

  function dismiss() {
    setDismissed(banner.version);
    try {
      localStorage.setItem(DISMISSED_KEY, String(banner.version));
    } catch {
      // Ignore storage quota / privacy mode errors.
    }
  }

  return (
    <aside
      className="server-announcement"
      data-tone={banner.tone}
      aria-label={tr("Объявление сервера", "Server announcement")}
    >
      <div className="server-announcement-copy">
        <Icon name={banner.tone === "warning" ? "alert" : "bell"} size={15} />
        <span>{banner.message}</span>
        {isSafeBannerUrl(banner.link_url) && (
          <a
            className="server-announcement-link"
            href={banner.link_url.trim()}
            target="_blank"
            rel="noopener noreferrer"
          >
            {banner.link_label || tr("Подробнее", "Learn more")}
            <Icon name="arrow" size={13} />
          </a>
        )}
      </div>
      <button
        type="button"
        className="server-announcement-dismiss"
        aria-label={tr("Скрыть объявление", "Dismiss announcement")}
        onClick={dismiss}
      >
        <Icon name="close" size={14} />
      </button>
    </aside>
  );
}
