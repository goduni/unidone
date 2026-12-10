import { useState } from "react";
import { useTr } from "./i18n";
import { IconButton } from "./ui";

export function Theme() {
  const { tr } = useTr();
  const [dark, setDark] = useState(
    () => document.documentElement.dataset.theme === "dark",
  );
  return (
    <IconButton
      icon={dark ? "sun" : "moon"}
      label={
        dark
          ? tr("Светлая тема", "Light theme")
          : tr("Тёмная тема", "Dark theme")
      }
      onClick={() => {
        const next = dark ? "light" : "dark";
        document.documentElement.dataset.theme = next;
        localStorage.setItem("theme", next);
        setDark(!dark);
      }}
    />
  );
}
