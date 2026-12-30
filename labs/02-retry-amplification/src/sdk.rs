use std::io;

const MAX_ATTEMPTS: u8 = 3;

pub fn send(mut request: impl FnMut(u8) -> io::Result<u16>) -> io::Result<u16> {
    for attempt in 1..MAX_ATTEMPTS {
        let status = request(attempt)?;
        if status != 503 {
            return Ok(status);
        }
    }
    request(MAX_ATTEMPTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_on_third_attempt() {
        let mut attempts = Vec::new();
        let status = send(|attempt| {
            attempts.push(attempt);
            Ok(if attempt == 3 { 200 } else { 503 })
        });
        assert_eq!(status.unwrap(), 200);
        assert_eq!(attempts, [1, 2, 3]);
    }

    #[test]
    fn returns_third_503_without_retrying_again() {
        let mut attempts = Vec::new();
        let status = send(|attempt| {
            attempts.push(attempt);
            Ok(503)
        });
        assert_eq!(status.unwrap(), 503);
        assert_eq!(attempts, [1, 2, 3]);
    }

    #[test]
    fn returns_other_statuses_immediately() {
        for status in [200, 404, 429, 500, 502, 504] {
            let result = send(|attempt| {
                assert_eq!(attempt, 1);
                Ok(status)
            });
            assert_eq!(result.unwrap(), status);
        }
    }

    #[test]
    fn propagates_io_error_after_a_503() {
        let error = send(|attempt| match attempt {
            1 => Ok(503),
            2 => Err(io::Error::from(io::ErrorKind::TimedOut)),
            _ => panic!("retried an I/O error"),
        });
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}
