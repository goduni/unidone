import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { navigate } from "../../src/app/navigation";

async function waitFor<T extends Element>(selector: string): Promise<T> {
  for (let i = 0; i < 100; i++) {
    const element = document.querySelector<T>(selector);
    if (element) return element;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw Error("Missing " + selector + " at " + location.href);
}

async function check() {
  const space = "/spaces/s";
  const project = space + "/projects/p";
  history.replaceState(null, "", "/home");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await waitFor(".nav-projects a");
  navigate(space);
  const row = await waitFor<HTMLAnchorElement>(
    ".space-directory .resource-link",
  );
  if (
    row.textContent?.includes("Печать") !== true ||
    document.querySelector(".task-list")
  )
    throw Error("Expected a project directory");
  const menu = await waitFor(".nav-projects");
  const names = [...menu.querySelectorAll("a")].map((a) => a.textContent);
  if (
    names.join(",") !== "Печать,Книги" ||
    menu.querySelector("[aria-current]")
  )
    throw Error("Expected the space's projects in the sidebar");
  if (
    document.querySelector('aside nav a[href="/account/connections"]') ||
    !document.querySelector('aside .account-link[href="/account/connections"]')
  )
    throw Error("Account settings should be reached through the profile");
  row.click();
  const about = await waitFor<HTMLAnchorElement>(".project-settings-link");
  if (
    location.pathname !== project + "/boards/first" ||
    about.pathname !== project ||
    about.textContent !== "О проекте"
  )
    throw Error("Incorrect project destination");
  if (document.querySelector('aside a[href="' + project + '"]'))
    throw Error("Duplicate project link in sidebar");
  const second = await waitFor<HTMLAnchorElement>(
    '.nav-projects a[href*="/projects/q"]',
  );
  second.click();
  await waitFor(
    '.nav-projects a[aria-current="location"][href*="/projects/q/boards/first"]',
  );
  await waitFor(".task-list, .board-empty");
  if (document.querySelectorAll(".space-nav a[aria-current]").length !== 1)
    throw Error("Expected only the current project to be selected");
  history.back();
  await waitFor(
    '.nav-projects a[aria-current="location"][href*="/projects/p/boards/first"]',
  );
  history.back();
  await waitFor(".space-directory");
  navigate(space + "?project=p&board=second");
  await waitFor(".task-list, .board-empty");
  if (location.pathname !== project + "/boards/second")
    throw Error("Bookmark lost its board");
  const active = document.querySelector<HTMLAnchorElement>(
    ".nav-projects a[aria-current]",
  );
  if (active?.href !== location.href)
    throw Error("Current project link lost the board view");
  history.back();
  await waitFor(".space-directory");
  navigate(project + "/boards/deleted");
  await waitFor(".feedback-error");
  const recovery = document.querySelector<HTMLAnchorElement>(
    ".project-settings-link",
  );
  if (recovery?.pathname !== project)
    throw Error("Board loading error hid project navigation");
  return "ok";
}

void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
