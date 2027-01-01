use scope_protocol::{PART, Picture, Request, Samples, Setting, Settings};

#[test]
fn requests() {
    let plain = [
        Request::FirstPart,
        Request::NextPart,
        Request::Settings,
        Request::Record,
        Request::Samples,
        Request::StopRecording,
        Request::Hold,
    ];
    let changes = Setting::ALL.map(|setting| Request::Change(setting, -20_000));
    for request in plain.into_iter().chain(changes) {
        assert_eq!(Request::from_bytes(&request.to_bytes()), Some(request));
    }
    // As the original has them, and it does not look at the two bytes before the command.
    assert_eq!(Request::NextPart.to_bytes(), [0xee, 0xff, 0xc0, 0xa5, 0, 0, 2, 0]);
    let parse = |tail: [u8; 4]| {
        let [a, b, c, d] = tail;
        Request::from_bytes(&[0xee, 0xff, 0xc0, 0xa5, a, b, c, d])
    };
    assert_eq!(parse([7, 9, 1, 0]), Some(Request::FirstPart));
    for unknown in [[0, 0, 0, 0], [0, 0, 8, 0], [0, 0, 255, 0], [0, 0, 22, 1], [0, 0, 1, 2]] {
        assert_eq!(parse(unknown), None, "{unknown:?}");
    }
    assert_eq!(Request::from_bytes(&[0xee, 0xff, 0xc0, 0xa4, 0, 0, 1, 0]), None);
    // The original would answer these.
    assert!(changes.iter().all(|change| !matches!(change.to_bytes()[6..], [1 | 2, 0])));
}

#[test]
fn settings() {
    let picture = Picture {
        count: 0xfedc_ba98,
        time: 2000,
        width: 512,
        ranges: [0, 7, 3],
        offsets: [-20_000, 20_000, 1],
    };
    let mut number = -3;
    let value = |_| {
        number += 1000;
        number
    };
    let mut settings = Settings::new(value, picture);
    assert_eq!(settings.get(Setting::Run), 997);
    assert_eq!(settings.get(Setting::Coupling(2)), 21_997);
    settings.set(Setting::Range(1), 5);
    let bytes = settings.to_bytes();
    assert_eq!(Settings::from_bytes(&bytes), Some(settings));
    assert_eq!(settings.get(Setting::Range(1)), 5);
    for other in [[0; PART], Samples::new(0, 0, 0, [].into_iter()).to_bytes()] {
        assert_eq!(Settings::from_bytes(&other), None);
    }
}

#[test]
fn samples() {
    for count in [0, 1, Samples::MOST, Samples::MOST + 5] {
        let frames = (0..count as i16).map(|i| [i, -i, 200 * i]);
        let samples = Samples::new(u32::MAX - 1, 3, 12_000, frames.clone());
        let back = Samples::from_bytes(&samples.to_bytes()).unwrap();
        assert_eq!(back, samples);
        assert_eq!((back.first, back.gaps, back.waiting), (u32::MAX - 1, 3, 12_000));
        assert!(back.frames().iter().copied().eq(frames.take(Samples::MOST)));
    }
    let mut wrong = Samples::new(0, 0, 0, [].into_iter()).to_bytes();
    wrong[2] = Samples::MOST as u8 + 1;
    assert_eq!(Samples::from_bytes(&wrong), None);
    assert_eq!(Samples::from_bytes(&[0; PART]), None);
}
