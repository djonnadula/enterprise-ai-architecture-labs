//! Measure the work caused by one stock read. Each run has three fresh
//! loopback listeners and one trace. There is no external traffic or model call.
mod gateway;
mod http;
mod sdk;

use http::{get, serve, Headers};
use std::{
    io,
    net::TcpListener,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
};

pub const BUDGET: usize = 3;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Plan {
    Base,
    Gateway,
    Sdk,
    Merged,
    Fixed,
}

pub const PLANS: [Plan; 5] = [
    Plan::Base,
    Plan::Gateway,
    Plan::Sdk,
    Plan::Merged,
    Plan::Fixed,
];

impl Plan {
    pub fn name(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Gateway => "gateway",
            Self::Sdk => "sdk",
            Self::Merged => "merged",
            Self::Fixed => "fixed",
        }
    }

    // Selected policy for the fixed path: catalog's SDK has sole retry ownership.
    // Keep the merged candidate accessible for the negative control.
    fn catalog_request(
        self,
        mut get_catalog: impl FnMut(u8) -> io::Result<u16>,
    ) -> io::Result<u16> {
        match self {
            Self::Gateway | Self::Merged => gateway::send(get_catalog),
            Self::Base | Self::Sdk | Self::Fixed => get_catalog(1),
        }
    }

    fn stock_request(
        self,
        mut get_inventory: impl FnMut(u8) -> io::Result<u16>,
    ) -> io::Result<u16> {
        match self {
            Self::Sdk | Self::Merged | Self::Fixed => sdk::send(get_inventory),
            Self::Base | Self::Gateway => get_inventory(1),
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Fault {
    Down,
    Healthy,
    Missing,
    RecoverAfter(u8),
}

impl Fault {
    pub fn label(self) -> String {
        match self {
            Self::Down => "down".into(),
            Self::Healthy => "healthy".into(),
            Self::Missing => "missing".into(),
            Self::RecoverAfter(n) => format!("recover:{n}"),
        }
    }
    fn response(self, prior_calls: usize) -> u16 {
        match self {
            Self::Down => 503,
            Self::Healthy => 200,
            Self::Missing => 404,
            Self::RecoverAfter(n) if prior_calls < usize::from(n) => 503,
            Self::RecoverAfter(_) => 200,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    pub gateway: u8,
    pub sdk: u8,
    pub status: u16,
}

#[derive(Debug)]
pub struct Trace {
    pub plan: Plan,
    pub fault: Fault,
    pub id: u64,
    pub status: u16,
    pub gateway: usize,
    pub catalog: usize,
    pub calls: Vec<Call>,
}

impl Trace {
    pub fn within_budget(&self) -> bool {
        self.gateway == 1 && (1..=BUDGET).contains(&self.calls.len())
    }
    // JSON fields are numeric, or labels from closed enums above.
    pub fn json(&self) -> String {
        let calls = self
            .calls
            .iter()
            .map(|c| {
                format!(
                    r#"{{"gateway":{},"sdk":{},"status":{}}}"#,
                    c.gateway, c.sdk, c.status
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"plan":"{}","fault":"{}","id":{},"status":{},"gateway":{},"catalog":{},"calls":[{}]}}"#,
            self.plan.name(),
            self.fault.label(),
            self.id,
            self.status,
            self.gateway,
            self.catalog,
            calls
        )
    }
}

fn require(value: bool) -> io::Result<()> {
    if value {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inconsistent trace headers",
        ))
    }
}

// Signal all workers on the error path as well as the normal path.
struct Shutdown<'a>(&'a AtomicBool);
impl Drop for Shutdown<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub fn run(plan: Plan, fault: Fault) -> io::Result<Trace> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let gateway = TcpListener::bind("127.0.0.1:0")?;
    let catalog = TcpListener::bind("127.0.0.1:0")?;
    let inventory = TcpListener::bind("127.0.0.1:0")?;
    let edge = gateway.local_addr()?;
    let service = catalog.local_addr()?;
    let stock = inventory.local_addr()?;
    let stop = AtomicBool::new(false);
    let mut gateway_count = 0;
    let mut catalog_count = 0;
    let mut calls = Vec::new();

    let status = thread::scope(|scope| -> io::Result<u16> {
        let shutdown = Shutdown(&stop);
        let backend = scope.spawn(|| {
            serve(inventory, &stop, |h| {
                require(h.id == id && h.gateway > 0 && h.sdk > 0)?;
                let status = fault.response(calls.len());
                calls.push(Call {
                    gateway: h.gateway,
                    sdk: h.sdk,
                    status,
                });
                Ok(status)
            })
        });
        let middle = scope.spawn(|| {
            serve(catalog, &stop, |h| {
                require(h.id == id && h.gateway > 0 && h.sdk == 0)?;
                catalog_count += 1;
                plan.stock_request(|sdk| get(stock, Headers { sdk, ..h }))
            })
        });
        let front = scope.spawn(|| {
            serve(gateway, &stop, |h| {
                require(h.id == id && h.gateway == 0 && h.sdk == 0)?;
                gateway_count += 1;
                plan.catalog_request(|gateway| get(service, Headers { gateway, ..h }))
            })
        });
        let response = get(
            edge,
            Headers {
                id,
                gateway: 0,
                sdk: 0,
            },
        );
        drop(shutdown);
        for worker in [backend, middle, front] {
            worker
                .join()
                .map_err(|_| io::Error::other("HTTP worker panicked"))??;
        }
        response
    })?;
    require(gateway_count == 1 && catalog_count > 0 && !calls.is_empty())?;
    Ok(Trace {
        plan,
        fault,
        id,
        status,
        gateway: gateway_count,
        catalog: catalog_count,
        calls,
    })
}
