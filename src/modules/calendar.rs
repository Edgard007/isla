use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::info;
use windows::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

const POLL_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default)]
pub struct CalendarState {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub day_of_week: u8, // 0=Sunday … 6=Saturday
    pub hour: u8,
    pub minute: u8,
}

impl CalendarState {
    pub fn day_name(&self) -> &'static str {
        match self.day_of_week {
            0 => "Sun",
            1 => "Mon",
            2 => "Tue",
            3 => "Wed",
            4 => "Thu",
            5 => "Fri",
            6 => "Sat",
            _ => "???",
        }
    }

    pub fn month_name(&self) -> &'static str {
        match self.month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            12 => "Dec",
            _ => "???",
        }
    }
}

pub struct CalendarModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl CalendarModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for CalendarModule {
    fn name(&self) -> &'static str {
        "calendar"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-calendar".into())
            .spawn(move || calendar_thread(tx, stop_rx))?;

        info!("Calendar module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn calendar_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    loop {
        // SAFETY: GetLocalTime returns a valid SYSTEMTIME by value in windows 0.56.
        let st: SYSTEMTIME = unsafe { GetLocalTime() };
        let state = CalendarState {
            year: st.wYear,
            month: st.wMonth as u8,
            day: st.wDay as u8,
            day_of_week: st.wDayOfWeek as u8,
            hour: st.wHour as u8,
            minute: st.wMinute as u8,
        };
        let _ = tx.send(ModuleEvent::Calendar(state));

        std::thread::sleep(POLL_INTERVAL);
        if stop_rx.try_recv().is_ok() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_names_cover_all_days() {
        for dow in 0u8..=6 {
            let s = CalendarState {
                day_of_week: dow,
                ..Default::default()
            };
            assert_ne!(s.day_name(), "???");
        }
    }

    #[test]
    fn month_names_cover_all_months() {
        for m in 1u8..=12 {
            let s = CalendarState {
                month: m,
                ..Default::default()
            };
            assert_ne!(s.month_name(), "???");
        }
    }
}
