import { createRoot } from "react-dom/client";
import { useRead, Result } from "../../src/shared/read";
const old = Promise.withResolvers<string>();
const requested = Promise.withResolvers<void>();
function Screen({ project }: { project: string }) {
  const data = useRead(project, async () => {
    if (project === "previous") {
      requested.resolve();
      return old.promise;
    }
    return project;
  });
  return <Result data={data}>{(name) => <p>{name}</p>}</Result>;
}
async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("div")),
  );
  root.render(<Screen project="previous" />);
  await requested.promise;
  root.render(<Screen project="current" />);
  while (!document.querySelector("p"))
    await new Promise((r) => setTimeout(r, 10));
  old.resolve("previous");
  await new Promise((r) => setTimeout(r, 50));
  await fetch("/result", {
    method: "POST",
    body: document.querySelector("p")?.textContent ?? "",
  });
}
void check();
