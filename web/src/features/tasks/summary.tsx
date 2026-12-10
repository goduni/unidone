import { useCurrentMinute } from "../../shared/date";
import { useTr } from "../../shared/i18n";
import { Icon, StatusMark, shortDate } from "../../shared/ui";
import { BoardCompletion } from "./completion";
import type { ProjectData, TaskSummary } from "./model";

export function BoardSummary({
  project,
  columns,
  rows,
}: {
  project: string;
  columns: ProjectData["boards"][number]["columns"];
  rows: TaskSummary[];
}) {
  const { tr } = useTr();
  const now = useCurrentMinute();
  const due = rows
    .filter((t) => !t.is_complete && t.due_at && Date.parse(t.due_at) >= now)
    .sort((a, b) => Date.parse(a.due_at!) - Date.parse(b.due_at!))
    .slice(0, 3);
  const discussed = rows
    .filter((t) => t.comment_count > 0)
    .sort((a, b) => b.comment_count - a.comment_count)
    .slice(0, 3);
  return (
    <div className="board-summary">
      <section>
        <div className="section-title">
          <h2>{tr("Задачи по статусам", "Tasks by status")}</h2>
          <BoardCompletion tasks={rows} />
        </div>
        <ul className="timeline">
          {columns.map((c, i) => {
            const inColumn = rows.filter((t) => t.column_id === c.id),
              first = inColumn[0];
            return (
              <li key={c.id}>
                <StatusMark done={c.is_complete} index={i} />
                <div>
                  <b>{c.name}</b>
                  {first ? (
                    <a href={project + "/tasks/" + first.id}>{first.title}</a>
                  ) : (
                    <small>{tr("Задач пока нет", "No tasks yet")}</small>
                  )}
                </div>
                <small>{inColumn.length}</small>
              </li>
            );
          })}
        </ul>
        {!columns.length && (
          <p>
            {tr("На доске пока нет колонок.", "This board has no columns yet.")}
          </p>
        )}
      </section>
      <div className="summary-details">
        <section>
          <h2>{tr("Ближайшие сроки", "Upcoming deadlines")}</h2>
          {due.length ? (
            <ul className="digest">
              {due.map((t) => (
                <li key={t.id}>
                  <time>{shortDate(t.due_at!)}</time>
                  <a href={project + "/tasks/" + t.id}>
                    {t.title}
                    <small>{t.reference}</small>
                  </a>
                </li>
              ))}
            </ul>
          ) : (
            <p>
              {tr("Предстоящих сроков пока нет.", "No upcoming deadlines yet.")}
            </p>
          )}
        </section>
        <section>
          <h2>{tr("Обсуждение", "Discussion")}</h2>
          {discussed.length ? (
            <ul className="digest">
              {discussed.map((t) => (
                <li key={t.id}>
                  <span>
                    <Icon name="message" size={14} /> {t.comment_count}
                  </span>
                  <a href={project + "/tasks/" + t.id}>
                    {t.title}
                    <small>{t.reference}</small>
                  </a>
                </li>
              ))}
            </ul>
          ) : (
            <p>{tr("Комментариев пока нет.", "No comments yet.")}</p>
          )}
        </section>
      </div>
    </div>
  );
}
