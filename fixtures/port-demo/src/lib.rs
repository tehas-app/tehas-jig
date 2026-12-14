//! A scratch crate for the port jig.

pub mod harness;

#[cfg(test)]
mod tests {
    use crate::harness::faulty::{Faulty, HarnessOp};
    use crate::harness::run_laws::run_laws;
    use crate::harness::*;

    struct Pi;
    impl Harness for Pi {
        fn start(&mut self, _a: &Attempt, _l: Limits) -> Result<Start, HarnessError> {
            Ok(Start { image: "pi".into() })
        }
        fn features(&mut self) -> Result<Features, HarnessError> {
            Ok(Features(vec!["lean".into()]))
        }
    }

    #[test]
    fn the_adapter_keeps_the_laws() {
        assert_eq!(run_laws(&mut Pi), vec![]);
    }

    #[test]
    fn faulty_fails_the_chosen_calls() {
        let mut f =
            Faulty::new(Pi).fail_after(HarnessOp::Features, 1, Some(1), HarnessError::Missing);
        assert!(f.features().is_ok());
        assert_eq!(f.features(), Err(HarnessError::Missing));
        assert!(f.features().is_ok());
        assert_eq!(f.calls(HarnessOp::Features), 3);
        let broken = run_laws(&mut Faulty::new(Pi).fail(HarnessOp::Start, HarnessError::Missing));
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].law, "laws::a_start_names_an_image");
    }
}
