use crate::{
    error::{DevHubError, Result},
    state::State,
};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, Mutex, OnceLock},
};

type Mutation = Box<dyn FnOnce(&mut State) -> Result<()> + Send>;

enum Request {
    Mutate {
        root: PathBuf,
        op: Mutation,
        done: mpsc::Sender<Result<()>>,
    },
}

/// Single writer for `state.json`.
///
/// Every mutation is serialized through one dedicated thread performing
/// load -> modify -> atomic save, so concurrent install/use/uninstall tasks
/// can never interleave their read-modify-write cycles.
pub struct StateWriter {
    tx: mpsc::Sender<Request>,
}

static WRITER: OnceLock<StateWriter> = OnceLock::new();

pub fn state_writer() -> &'static StateWriter {
    WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Request>();
        std::thread::Builder::new()
            .name("devhub-state-writer".into())
            .spawn(move || {
                while let Ok(Request::Mutate { root, op, done }) = rx.recv() {
                    let result = (|| -> Result<()> {
                        let _guard = crate::util::lock(&crate::state::state_path(&root))?;
                        let mut state = State::load(&root)?;
                        op(&mut state)?;
                        state.save(&root)
                    })();
                    let _ = done.send(result);
                }
            })
            .expect("failed to spawn newenv state writer");
        StateWriter { tx }
    })
}

impl StateWriter {
    pub fn mutate<F>(&self, root: PathBuf, op: F) -> Result<()>
    where
        F: FnOnce(&mut State) -> Result<()> + Send + 'static,
    {
        let (done_tx, done_rx) = mpsc::channel();
        self.tx
            .send(Request::Mutate {
                root,
                op: Box::new(op),
                done: done_tx,
            })
            .map_err(|_| DevHubError::NotFound("state writer stopped".into()))?;
        done_rx
            .recv()
            .map_err(|_| DevHubError::NotFound("state writer stopped".into()))?
    }

    /// Serialize a mutation and return a value computed from the committed state.
    pub fn mutate_with<F, R>(&self, root: PathBuf, op: F) -> Result<R>
    where
        F: FnOnce(&mut State) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        let slot = Arc::new(Mutex::new(None));
        let writer_slot = slot.clone();
        self.mutate(root, move |state| {
            let value = op(state)?;
            *writer_slot
                .lock()
                .map_err(|_| DevHubError::NotFound("state result lock poisoned".into()))? =
                Some(value);
            Ok(())
        })?;
        slot.lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .ok_or_else(|| DevHubError::NotFound("state mutation produced no result".into()))
    }
}
