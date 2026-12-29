use crate::strings::Strings;
use bytepad_plugin::{Event, Permission, Request, Response};
use std::fmt;
use wasmi::{
    CompilationMode, Config, Engine, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc,
    TypedResumableCall, Val,
};

pub trait Host {
    fn answer(&mut self, plugin: &str, request: Request) -> Response;
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub fuel: u64,
    pub command_fuel: u64,
    pub memory: usize,
    pub message: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 1_000_000_000,
            command_fuel: 5_000_000_000,
            memory: 256 * 1024 * 1024,
            message: 128 * 1024 * 1024,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("{0}")]
    Plugin(String),
    #[error("time limit exceeded")]
    OutOfFuel,
    #[error("invalid message")]
    Message,
    #[error("{0}")]
    Engine(#[from] wasmi::Error),
    #[error("{0}")]
    Read(#[from] std::io::Error),
}

impl RunError {
    pub fn is_fatal(&self) -> bool {
        !matches!(self, Self::Plugin(_))
    }
}

#[derive(Debug)]
struct Pending {
    pointer: u32,
    len: u32,
}

impl fmt::Display for Pending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("pending request")
    }
}

impl wasmi::errors::HostError for Pending {}

pub struct Instance {
    store: Store<StoreLimits>,
    memory: Memory,
    allocate: TypedFunc<u32, u32>,
    event: TypedFunc<(u32, u32), u64>,
    limits: Limits,
}

impl Instance {
    pub fn new(wasm: &[u8], limits: Limits) -> Result<Self, RunError> {
        let mut config = Config::default();
        config.consume_fuel(true).compilation_mode(CompilationMode::Lazy);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, wasm)?;
        let mut linker = Linker::<StoreLimits>::new(&engine);
        linker
            .func_wrap(
                "bytepad",
                "request",
                |pointer: u32, len: u32| -> Result<u64, wasmi::Error> {
                    Err(wasmi::Error::host(Pending { pointer, len }))
                },
            )
            .map_err(wasmi::Error::from)?;
        let guard = StoreLimitsBuilder::new()
            .memory_size(limits.memory)
            .memories(1)
            .tables(4)
            .table_elements(100_000)
            .instances(1)
            .build();
        let mut store = Store::new(&engine, guard);
        store.limiter(|guard| guard);
        store.set_fuel(limits.fuel)?;
        let instance = linker.instantiate_and_start(&mut store, &module)?;
        let memory = instance.get_memory(&store, "memory").ok_or(RunError::Message)?;
        Ok(Self {
            allocate: instance.get_typed_func(&store, "bytepad_alloc")?,
            event: instance.get_typed_func(&store, "bytepad_event")?,
            store,
            memory,
            limits,
        })
    }

    fn read(&self, pointer: u32, len: u32) -> Result<Vec<u8>, RunError> {
        let start = pointer as usize;
        let end = start.checked_add(len as usize).ok_or(RunError::Message)?;
        if len as usize > self.limits.message {
            return Err(RunError::Message);
        }
        let bytes = self.memory.data(&self.store).get(start..end).ok_or(RunError::Message)?;
        Ok(bytes.to_vec())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(u32, u32), RunError> {
        let len = u32::try_from(bytes.len()).map_err(|_| RunError::Message)?;
        let pointer = self.allocate.call(&mut self.store, len).map_err(classify)?;
        self.memory
            .write(&mut self.store, pointer as usize, bytes)
            .map_err(|_| RunError::Message)?;
        Ok((pointer, len))
    }

    pub fn send(
        &mut self,
        plugin: &str,
        permissions: &[Permission],
        strings: &Strings,
        event: &Event,
        host: &mut dyn Host,
    ) -> Result<(), RunError> {
        let fuel = match event.kind() {
            Some(_) => self.limits.fuel,
            None => self.limits.command_fuel,
        };
        self.store.set_fuel(fuel)?;
        let message = serde_json::to_vec(event).map_err(|_| RunError::Message)?;
        let arguments = self.write(&message)?;
        let mut call = self
            .event
            .call_resumable(&mut self.store, arguments)
            .map_err(classify)?;
        let packed = loop {
            let pending = match call {
                TypedResumableCall::Finished(packed) => break packed,
                TypedResumableCall::OutOfFuel(_) => return Err(RunError::OutOfFuel),
                TypedResumableCall::HostTrap(pending) => pending,
            };
            let Some(&Pending { pointer, len }) = pending.host_error().downcast_ref::<Pending>() else {
                return Err(RunError::Message);
            };
            let response = match serde_json::from_slice::<Request>(&self.read(pointer, len)?) {
                Ok(Request::Translate(key)) => Response::Text(strings.get(&key).map(str::to_owned)),
                Ok(request) => match request.permission() {
                    Some(needed) if !permissions.contains(&needed) => {
                        Response::Failed(format!("missing permission: {needed:?}").to_lowercase())
                    }
                    _ => host.answer(plugin, request),
                },
                Err(error) => Response::Failed(error.to_string()),
            };
            let reply = serde_json::to_vec(&response).map_err(|_| RunError::Message)?;
            let (pointer, len) = self.write(&reply)?;
            let packed = u64::from(pointer) << 32 | u64::from(len);
            call = pending
                .resume(&mut self.store, &[Val::I64(packed as i64)])
                .map_err(classify)?;
        };
        if packed == 0 {
            return Ok(());
        }
        let text = self.read((packed >> 32) as u32, packed as u32)?;
        Err(RunError::Plugin(
            String::from_utf8_lossy(&text).chars().take(500).collect(),
        ))
    }
}

fn classify(error: wasmi::Error) -> RunError {
    if error.as_trap_code() == Some(wasmi::TrapCode::OutOfFuel) {
        RunError::OutOfFuel
    } else {
        RunError::Engine(error)
    }
}
