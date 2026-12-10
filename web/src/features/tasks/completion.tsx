import { Completion } from "../../shared/ui";
import type { TaskSummary } from "./model";

export function BoardCompletion({ tasks }: { tasks: readonly TaskSummary[] }) {
  return (
    <Completion
      done={tasks.filter((task) => task.is_complete).length}
      total={tasks.length}
    />
  );
}
