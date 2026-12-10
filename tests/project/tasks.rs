use super::{CREATED, Studio, studio};
use std::time::Duration;
use unidone::{Board, BoardColumn, Completion, NewAttachment, NewTask, Project, Task, TaskError};
use uuid::{Uuid, Version};

type BoardColumnId<'board> = (&'board Board, Uuid);

fn draft<'input>(column: BoardColumnId<'input>, parent: Option<&'input Task>) -> NewTask<'input> {
    NewTask {
        title: "Release".into(),
        description: None,
        column,
        parent,
        assignee_id: None,
        created_at: CREATED,
    }
}

fn file(key: &str) -> NewAttachment {
    NewAttachment {
        file_name: "design.png".into(),
        storage_key: key.into(),
        content_type: "image/png".into(),
        size_bytes: 512,
    }
}

fn create(
    studio: &Studio,
    project: &mut Project,
    column: BoardColumnId<'_>,
    parent: Option<&Task>,
) -> Task {
    try_create(studio, project, draft(column, parent)).expect("valid task")
}

fn try_create(
    studio: &Studio,
    project: &mut Project,
    spec: NewTask<'_>,
) -> Result<Task, TaskError> {
    Task::new(project, studio.owner, spec)
}

fn complete(task: &Task, column: Option<&BoardColumn>) -> bool {
    task.is_complete(column.expect("column"))
        .expect("current column")
}

fn add_column(board: &mut Board, name: &str) -> Uuid {
    board
        .add_column(name.into(), CREATED)
        .expect("valid column")
}

fn ready_project(studio: &Studio) -> (Project, Board, Uuid) {
    let (project, mut board) = studio.with_board("web");
    let ready = add_column(&mut board, "Ready");
    (project, board, ready)
}

fn attach(task: &mut Task, user_id: Uuid, key: &str) -> Uuid {
    task.attach(user_id, file(key), CREATED)
        .expect("valid attachment")
}

#[test]
fn foreign_parents_and_columns_do_not_consume_a_project_number() {
    let studio = studio();
    let (mut web, mut web_board) = studio.with_board("web");
    let ready = add_column(&mut web_board, "Ready");
    let (mut ops, mut board) = studio.with_board("ops");
    let id = add_column(&mut board, "Ready");
    let column = (&board, id);
    let parent = create(&studio, &mut ops, column, None);
    let foreign_parent =
        try_create(&studio, &mut web, draft((&web_board, ready), Some(&parent))).err();
    let foreign_column = try_create(&studio, &mut web, draft(column, None)).err();
    assert_eq!(foreign_parent, Some(TaskError::UnknownParent));
    assert_eq!(foreign_column, Some(TaskError::DifferentProject));
    let web_task = create(&studio, &mut web, (&web_board, ready), None);
    let web_ref = web_task.reference(&web).expect("web task");
    let ops_ref = parent.reference(&ops).expect("ops task");
    assert_eq!(web_ref, "WEB-1");
    assert_eq!(ops_ref, "OPS-1");
}

#[test]
fn a_parent_can_group_tasks_on_two_boards() {
    let studio = studio();
    let (mut project, mut first) = studio.with_board("web");
    let front = add_column(&mut first, "Ready");
    let mut second = Board::new(project.id(), "Ops".into(), CREATED).expect("board");
    let ops = add_column(&mut second, "Ready");
    let parent = create(&studio, &mut project, (&first, front), None);
    let mut child = create(&studio, &mut project, (&first, front), Some(&parent));
    let other = create(&studio, &mut project, (&second, ops), Some(&parent));
    let transfer = child.move_to_column(second.column(ops).expect("ops column"), CREATED);
    assert_eq!(transfer, Err(TaskError::DifferentBoard));
    assert_eq!(child.column_id(), front);
    assert_eq!(other.parent_id(), Some(parent.id()));
    assert_eq!(other.reference(&project).expect("reference"), "WEB-3");
}

#[test]
fn finishing_a_board_task_does_not_close_its_parent() {
    let studio = studio();
    let (mut project, mut board, ready) = ready_project(&studio);
    let shipped = add_column(&mut board, "Shipped");
    board
        .set_column_completion(shipped, Completion::Complete, CREATED)
        .expect("done column");
    let parent = create(&studio, &mut project, (&board, ready), None);
    let mut child = create(&studio, &mut project, (&board, ready), Some(&parent));
    assert!(!complete(&child, board.column(ready)), "starts open");
    child
        .move_to_column(board.column(shipped).expect("shipped column"), CREATED)
        .expect("same board");
    assert!(complete(&child, board.column(shipped)), "child shipped");
    assert!(
        !complete(&parent, board.column(ready)),
        "parent remains open"
    );
}

#[test]
fn task_and_attachment_record_their_author() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let writer = Uuid::new_v4();
    let mut task = Task::new(&mut project, writer, draft((&board, ready), None)).expect("member");
    let file_id = attach(&mut task, writer, "uploads/42");
    let attachment = task.attachment(file_id).expect("attached file");
    assert_eq!(task.created_by(), writer);
    assert_eq!(attachment.uploaded_by(), writer);
    assert_eq!(attachment.storage_key(), "uploads/42");
}

#[test]
fn task_creation_records_the_supplied_author_id() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let author_id = Uuid::new_v4();
    let task =
        Task::new(&mut project, author_id, draft((&board, ready), None)).expect("valid task");
    assert_eq!(task.created_by(), author_id);
    assert_eq!(task.assignee_id(), None);
    assert_eq!(task.reference(&project).as_deref(), Ok("WEB-1"));
}

#[test]
fn a_task_can_be_created_assigned_then_reassigned_and_unassigned() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let first = Uuid::new_v4();
    let spec = NewTask {
        assignee_id: Some(first),
        ..draft((&board, ready), None)
    };
    let mut task = try_create(&studio, &mut project, spec).expect("assigned task");
    assert_eq!(task.assignee_id(), Some(first));
    let second = Uuid::new_v4();
    let changed = CREATED + Duration::from_secs(1);
    let later = changed + Duration::from_secs(2);
    task.set_assignee(Some(second), changed);
    assert_eq!(task.assignee_id(), Some(second));
    task.set_assignee(Some(second), later);
    assert_eq!(task.updated_at(), changed);
    task.set_assignee(None, later);
    assert_eq!(task.assignee_id(), None);
    assert_eq!(task.updated_at(), later);
    assert_eq!(task.created_by(), studio.owner);
}

#[test]
fn identically_named_attachments_are_independent_and_scoped_to_the_task() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let mut first = create(&studio, &mut project, (&board, ready), None);
    let mut second = create(&studio, &mut project, (&board, ready), None);
    let removed = attach(&mut first, studio.owner, "upload/a");
    let kept = attach(&mut first, studio.owner, "upload/b");
    let wrong_task = second.detach(removed, CREATED);
    assert_eq!(wrong_task, Err(TaskError::UnknownAttachment));
    first.detach(removed, CREATED).expect("remove one");
    let task = &first;
    assert_eq!(task.attachments().count(), 1);
    assert!(task.attachment(removed).is_none(), "first file removed");
    let remaining = task.attachment(kept).expect("second file");
    assert_eq!(remaining.file_name(), "design.png");
    assert_eq!(remaining.id().get_version(), Some(Version::Random));
    assert_eq!(task.id().get_version(), Some(Version::Random));
}

#[test]
fn rejected_edits_leave_the_task_unchanged() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let mut task = create(&studio, &mut project, (&board, ready), None);
    let later = CREATED + Duration::from_secs(2);
    let blank_title = task.rename(" ".into(), later);
    let missing_key = task.attach(studio.owner, file(""), later);
    assert_eq!(blank_title, Err(TaskError::BlankTitle));
    assert_eq!(missing_key, Err(TaskError::BlankStorageKey));
    assert_eq!(task.title(), "Release");
    assert_eq!(task.updated_at(), CREATED);
    assert_eq!(task.attachments().count(), 0);
}

#[test]
fn every_task_records_its_board_and_column() {
    let studio = studio();
    let (mut project, mut board) = studio.with_board("web");
    let column = add_column(&mut board, "Review");
    let on_board = create(&studio, &mut project, (&board, column), None);
    assert_eq!(on_board.project_id(), project.id());
    assert_eq!(
        (on_board.board_id(), on_board.column_id()),
        (board.id(), column)
    );
}

#[test]
fn a_task_reference_uses_its_own_project_key() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let other = studio.project("ops");
    let task = create(&studio, &mut project, (&board, ready), None);
    assert_eq!(task.reference(&other), Err(TaskError::DifferentProject));
}

#[test]
fn a_board_task_requires_its_actual_column_to_read_completion() {
    let studio = studio();
    let (mut project, mut board, ready) = ready_project(&studio);
    let done = add_column(&mut board, "Done");
    let task = create(&studio, &mut project, (&board, ready), None);
    assert_eq!(
        task.is_complete(board.column(done).expect("done")),
        Err(TaskError::UnknownColumn)
    );
    assert_eq!(
        task.is_complete(board.column(ready).expect("ready")),
        Ok(false)
    );
}

#[test]
fn unknown_column_on_the_selected_board_does_not_consume_a_number() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    let unknown = draft((&board, Uuid::new_v4()), None);
    assert_eq!(
        try_create(&studio, &mut project, unknown).err(),
        Some(TaskError::UnknownColumn)
    );
    let task = create(&studio, &mut project, (&board, ready), None);
    assert_eq!(task.number(), 1);
}

#[test]
fn archived_project_rejects_tasks_without_consuming_a_number() {
    let studio = studio();
    let (mut project, board, ready) = ready_project(&studio);
    project.archive(CREATED);
    assert_eq!(
        try_create(&studio, &mut project, draft((&board, ready), None)).err(),
        Some(TaskError::ProjectArchived)
    );
    project.restore(CREATED);
    assert_eq!(
        create(&studio, &mut project, (&board, ready), None).number(),
        1
    );
}

#[test]
fn deadline_changes_follow_the_tasks_updated_at_rules() {
    let studio = studio();
    let (mut project, board, column) = ready_project(&studio);
    let mut task = create(&studio, &mut project, (&board, column), None);
    let edited = CREATED
        .checked_add(Duration::from_secs(5))
        .expect("edit time");
    let later = edited
        .checked_add(Duration::from_secs(5))
        .expect("later edit time");
    task.set_due_at(Some(later), edited);
    assert_eq!(task.due_at(), Some(later));
    task.set_due_at(Some(later), later);
    assert_eq!(task.updated_at(), edited);
    task.set_due_at(None, later);
    assert_eq!(task.due_at(), None);
    assert_eq!(task.updated_at(), later);
}
