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
    fn retries_503_until_success_with_one_based_attempts() {
        for success_at in [2, 3] {
            let mut calls = 0;
            let status = send(|attempt| {
                calls += 1;
                assert_eq!(attempt, calls);
                Ok(if attempt < success_at { 503 } else { 200 })
            })
            .unwrap();

            assert_eq!(status, 200);
            assert_eq!(calls, success_at);
        }
    }

    #[test]
    fn returns_503_after_three_attempts() {
        let mut attempts = Vec::new();
        let status = send(|attempt| {
            attempts.push(attempt);
            Ok(503)
        })
        .unwrap();

        assert_eq!(status, 503);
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
    fn stops_on_io_error_during_retry() {
        let mut attempts = Vec::new();
        let error = send(|attempt| {
            attempts.push(attempt);
            if attempt == 1 {
                Ok(503)
            } else {
                Err(io::ErrorKind::TimedOut.into())
            }
        })
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(attempts, [1, 2]);
    }
}
