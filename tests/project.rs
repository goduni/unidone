//! Project metadata through the public domain interface.

#[cfg(test)]
mod project {
    mod tasks;
    use std::time::{Duration, SystemTime};
    use unidone::{
        ArchivedProject, BlankProjectName, Board, BoardError, CreateProjectError, EditProjectError,
        NewProject, Project, ProjectMember, ProjectRole, Space,
    };
    use uuid::{Uuid, Version};

    const CREATED: SystemTime = SystemTime::UNIX_EPOCH;
    const AVATAR: &str = "https://example.org/avatar.png";

    struct Studio {
        space: Space,
        owner: Uuid,
    }

    impl Studio {
        fn project(&self, key: &str) -> Project {
            self.create(details(key, "Release")).expect("project")
        }

        fn with_board(&self, key: &str) -> (Project, Board) {
            Project::create(self.space.id(), details(key, "Release"), CREATED)
                .expect("valid project")
        }
        fn create(&self, draft: NewProject) -> Result<Project, CreateProjectError> {
            Project::create(self.space.id(), draft, CREATED).map(|(project, _)| project)
        }
    }

    fn studio() -> Studio {
        let space = Space::new("Studio".into(), CREATED).expect("valid space");
        Studio {
            space,
            owner: Uuid::new_v4(),
        }
    }

    fn details(key: &str, name: &str) -> NewProject {
        NewProject {
            key: key.into(),
            name: name.into(),
            avatar_url: None,
            description: None,
        }
    }

    #[test]
    fn a_new_project_returns_its_first_empty_board() {
        let (project, board) = studio().with_board("web");
        assert_eq!(board.id().get_version(), Some(Version::Random));
        assert_eq!(board.project_id(), project.id());
        assert_eq!(board.name(), "Основная");
        assert_eq!(board.created_at(), project.created_at());
        assert_eq!(board.updated_at(), CREATED);
        assert!(board.columns().is_empty(), "columns are user-defined");
    }

    #[test]
    fn boards_can_be_created_and_renamed_independently() {
        let (project, initial) = studio().with_board("web");
        let mut extra = Board::new(project.id(), "Frontend".into(), CREATED).expect("board");
        let id = extra.id();
        let later = CREATED + Duration::from_secs(1);
        extra.rename("API".into(), later).expect("rename");
        assert_eq!(extra.name(), "API");
        assert_eq!(extra.id(), id);
        assert_eq!(extra.project_id(), project.id());
        assert_eq!(extra.updated_at(), later);
        assert_eq!(extra.created_at(), CREATED);
        assert_ne!(id, initial.id());
        assert_eq!(extra.rename(" ".into(), later), Err(BoardError::BlankName));
        assert_eq!(
            Board::new(project.id(), String::new(), later).err(),
            Some(BoardError::BlankName)
        );
    }

    #[test]
    fn columns_keep_their_order_and_belong_to_one_board() {
        let (project, mut board) = studio().with_board("web");
        let other = Board::new(project.id(), "Ops".into(), CREATED).expect("board");
        let later = CREATED + Duration::from_secs(1);
        let review = board.add_column("Review".into(), later).expect("column");
        let done = board.add_column("Done".into(), later).expect("column");
        assert_eq!(review.get_version(), Some(Version::Random));
        let names: Vec<_> = board
            .columns()
            .iter()
            .map(unidone::BoardColumn::name)
            .collect();
        assert_eq!(names, ["Review", "Done"]);
        let column = board.column(review).expect("review column");
        assert_eq!((column.id(), column.board_id()), (review, board.id()));
        assert!(other.column(done).is_none(), "scoped to board");
        assert_eq!(board.updated_at(), later);
    }

    #[test]
    fn invalid_column_changes_leave_the_board_unchanged() {
        let (_, mut board) = studio().with_board("web");
        let later = CREATED + Duration::from_secs(1);
        assert_eq!(
            board.add_column(" ".into(), later),
            Err(BoardError::BlankColumnName)
        );
        let outcome =
            board.set_column_completion(Uuid::new_v4(), unidone::Completion::Complete, later);
        assert_eq!(outcome, Err(BoardError::ColumnNotFound));
        assert_eq!(board.updated_at(), CREATED);
        assert!(board.columns().is_empty(), "rejected changes");
    }

    #[test]
    fn project_membership_links_the_project_and_user_directly() {
        let studio = studio();
        let project = studio.project("web");
        let member = ProjectMember::new(
            project.id(),
            studio.owner,
            ProjectRole::Administrator,
            CREATED,
        );
        assert_eq!(member.id().get_version(), Some(Version::Random));
        assert_eq!(member.project_id(), project.id());
        assert_eq!(member.user_id(), studio.owner);
        assert_eq!(member.role(), ProjectRole::Administrator);
        assert_eq!(member.joined_at(), CREATED);
    }

    #[test]
    fn project_belongs_to_its_space_from_creation() {
        let studio = studio();
        let project = studio
            .create(details("web", "Launch"))
            .expect("valid project");
        assert_eq!(project.space_id(), studio.space.id());
        assert_eq!(project.id().get_version(), Some(Version::Random));
        assert_ne!(project.id(), studio.space.id());
        assert_eq!(project.name(), "Launch");
        assert_eq!(project.key(), "WEB");
        assert_eq!(project.description(), None);
        assert_eq!(project.archived_at(), None);
        assert_eq!(project.avatar_url(), None);
        assert_eq!(project.created_at(), CREATED);
        assert_eq!(project.updated_at(), CREATED);
    }

    #[test]
    fn a_details_change_can_rename_the_project_and_clear_its_avatar() {
        let studio = studio();
        let draft = NewProject {
            avatar_url: Some(AVATAR.into()),
            ..details("WEB", "Draft")
        };
        let mut project = studio.create(draft).expect("valid project");
        assert_eq!(project.avatar_url(), Some(AVATAR));
        let changed = CREATED + Duration::from_secs(1);
        project
            .update_details("Launch".into(), None, changed)
            .expect("valid change");
        project
            .update_details("Launch".into(), None, changed + Duration::from_secs(1))
            .expect("retry");
        assert_eq!(project.name(), "Launch");
        assert_eq!(project.key(), "WEB");
        assert_eq!(project.avatar_url(), None);
        assert_eq!(project.created_at(), CREATED);
        assert_eq!(project.updated_at(), changed);
    }

    #[test]
    fn blank_names_are_rejected_before_any_details_change() {
        let studio = studio();
        assert_eq!(
            studio.create(details("WEB", " ")).err(),
            Some(CreateProjectError::Name(BlankProjectName))
        );
        let mut project = studio
            .create(details("WEB", "Launch"))
            .expect("valid project");
        let changed = CREATED + Duration::from_secs(1);
        assert_eq!(
            project.update_details(String::new(), Some(AVATAR.into()), changed),
            Err(EditProjectError::Name(BlankProjectName))
        );
        assert_eq!(project.name(), "Launch");
        assert_eq!(project.avatar_url(), None);
        assert_eq!(project.updated_at(), CREATED);
    }

    #[test]
    fn project_key_is_nonblank_trimmed_and_uppercased() {
        let studio = studio();
        assert_eq!(
            studio.create(details("  ", "Draft")).err(),
            Some(CreateProjectError::BlankKey)
        );
        let project = studio.create(details(" web ", "Site")).expect("valid key");
        assert_eq!(project.key(), "WEB");
    }

    #[test]
    fn description_can_be_supplied_edited_and_cleared() {
        let studio = studio();
        let draft = NewProject {
            description: Some("Original scope".into()),
            ..details("WEB", "Site")
        };
        let mut project = studio.create(draft).expect("valid project");
        assert_eq!(project.description(), Some("Original scope"));
        let edited = CREATED + Duration::from_secs(1);
        project
            .set_description(Some("Updated scope".into()), edited)
            .expect("active project");
        assert_eq!(project.description(), Some("Updated scope"));
        assert_eq!(project.updated_at(), edited);
        project
            .set_description(None, edited)
            .expect("active project");
        assert_eq!(project.description(), None);
    }

    #[test]
    fn archived_project_preserves_settings() {
        let mut project = studio().project("web");
        project.archive(CREATED);
        let later = CREATED + Duration::from_secs(1);
        assert_eq!(
            project.update_details("Changed".into(), Some(AVATAR.into()), later),
            Err(EditProjectError::Archived(ArchivedProject))
        );
        assert_eq!(
            project.set_description(Some("Changed".into()), later),
            Err(ArchivedProject)
        );
        assert_eq!(project.name(), "Release");
        assert_eq!(project.avatar_url(), None);
        assert_eq!(project.description(), None);
        assert_eq!(project.updated_at(), CREATED);
    }

    #[test]
    fn archiving_and_restoring_are_idempotent() {
        let studio = studio();
        let mut project = studio
            .create(details("WEB", "Site"))
            .expect("valid project");
        let archived = CREATED + Duration::from_secs(1);
        let restored = archived + Duration::from_secs(1);
        project.archive(archived);
        project.archive(restored);
        assert_eq!(project.archived_at(), Some(archived));
        assert_eq!(project.updated_at(), archived);
        project.restore(restored);
        project.restore(restored + Duration::from_secs(1));
        assert_eq!(project.archived_at(), None);
        assert_eq!(project.updated_at(), restored);
        assert_eq!(project.created_at(), CREATED);
        assert_eq!(project.key(), "WEB");
    }
}
