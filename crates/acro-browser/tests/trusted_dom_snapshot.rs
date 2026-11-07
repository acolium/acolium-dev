use acro_browser::{
    BrowserTask, BrowserTaskEvent, DocumentSnapshotCaptureOutcome, DocumentSnapshotLimits,
    DocumentSnapshotTakeOutcome, LatestDocumentSnapshot, NavigationController,
    PageTaskEnqueueOutcome, PageTaskRunOutcome, PageTaskRunner,
};
use acro_dom::{Attribute, Document, NodeKind};
use acro_foundation::NodeId;
use acro_script::{ScriptLimits, ScriptValue};

#[test]
fn created_nodes_publish_after_the_microtask_checkpoint_with_final_dom_state() {
    let generation = NavigationController::new("fixture://local/index.html").current_generation();
    let mut document = Document::new();
    let status = document
        .create_element("div", vec![Attribute::new("id", "status")])
        .expect("status element fits");
    let status_text = document.create_text("Ready").expect("status text fits");
    document
        .append_child(document.root(), status)
        .expect("status element is detached");
    document
        .append_child(status, status_text)
        .expect("status text is detached");
    let initial_revision = document.mutation_revision();

    let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
        .expect("page task runner starts");
    let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
    let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: status });
    assert!(matches!(
        runner.enqueue(task),
        PageTaskEnqueueOutcome::Queued(_)
    ));

    assert_eq!(
        runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "globalThis.status = document.getElementById('status'); globalThis.created = document.createElement('section'); globalThis.createdText = document.createTextNode('before'); status.appendChild(created); created.appendChild(createdText); globalThis.count = 0; const tick = () => { count++; if (count < 300) Promise.resolve().then(tick); else createdText.data = 'published'; }; Promise.resolve().then(tick); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        }),
        PageTaskRunOutcome::MicrotasksPending {
            task,
            jobs_attempted: 256,
        }
    );
    assert_eq!(
        runner.capture_document_snapshot(&mailbox),
        DocumentSnapshotCaptureOutcome::CheckpointPending
    );
    assert!(matches!(
        mailbox.take(generation),
        DocumentSnapshotTakeOutcome::Empty
    ));

    assert_eq!(
        runner.run_next(generation, |_, _| -> () {
            panic!("checkpoint dispatched twice")
        }),
        PageTaskRunOutcome::CheckpointComplete {
            task,
            jobs_attempted: 300,
        }
    );
    let expected_revision = initial_revision + 5;
    assert_eq!(
        runner.capture_document_snapshot(&mailbox),
        DocumentSnapshotCaptureOutcome::Published {
            revision: expected_revision,
        }
    );

    let DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation) else {
        panic!("the completed checkpoint should publish a document snapshot");
    };
    assert_eq!(snapshot.generation(), generation);
    assert_eq!(snapshot.revision(), expected_revision);

    let created = NodeId::from_index(3).expect("created section follows the fixture nodes");
    let created_text = NodeId::from_index(4).expect("created text follows the section");
    let status_text = NodeId::from_index(2).expect("fixture text node exists");
    let snapshot_document = snapshot.document();
    assert_eq!(
        snapshot_document
            .node(status)
            .and_then(|node| node.first_child()),
        Some(status_text)
    );
    assert_eq!(
        snapshot_document
            .node(status)
            .and_then(|node| node.first_child())
            .and_then(|node| {
                snapshot_document
                    .node(node)
                    .and_then(|node| node.next_sibling())
            }),
        Some(created)
    );
    assert_eq!(
        snapshot_document
            .node(created)
            .and_then(|node| node.parent()),
        Some(status)
    );
    assert_eq!(
        snapshot_document
            .node(created)
            .and_then(|node| node.first_child()),
        Some(created_text)
    );
    assert!(matches!(
        snapshot_document.node(created).map(|node| node.kind()),
        Some(NodeKind::Element(element)) if element.tag_name.as_ref() == "section"
    ));
    assert!(matches!(
        snapshot_document.node(created_text).map(|node| node.kind()),
        Some(NodeKind::Text(data)) if data.as_ref() == "published"
    ));
}
