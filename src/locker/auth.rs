//! The compositor never receives the password or a PAM response.
//! Linux-PAM ABI (pam_appl.h). Use the installed swaylock authentication policy.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null_mut;

pub fn account() -> Option<CString> {
    // Resolve by real uid, never from an environment variable.
    let pw = unsafe { libc::getpwuid(libc::getuid()) };
    if pw.is_null() {
        return None;
    }
    Some(unsafe { CStr::from_ptr((*pw).pw_name) }.to_owned())
}

// Linux amd64 has 4 KiB pages. Keep each mlock on its own page so that
// dropping a completed attempt cannot unlock a new input buffer.
#[repr(align(4096))]
struct Page([u8; 512]);

pub struct Secret {
    bytes: Box<Page>,
    len: usize,
}
impl Secret {
    pub fn new() -> Self {
        let bytes = Box::new(Page([0; 512]));
        assert_eq!(
            unsafe { libc::mlock(bytes.0.as_ptr().cast(), bytes.0.len()) },
            0
        );
        Self { bytes, len: 0 }
    }
    fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes.0[..self.len]).unwrap()
    }
    pub fn count(&self) -> usize {
        self.text().chars().count()
    }
    pub fn push(&mut self, c: char) {
        if !c.is_control() && self.len + c.len_utf8() < self.bytes.0.len() {
            self.len += c.encode_utf8(&mut self.bytes.0[self.len..]).len();
        }
    }
    pub fn backspace(&mut self) {
        if let Some((start, _)) = self.text().char_indices().last() {
            for b in &mut self.bytes.0[start..self.len] {
                unsafe { std::ptr::write_volatile(b, 0) }
            }
            self.len = start;
        }
    }
    pub fn clear(&mut self) {
        for b in self.bytes.0.iter_mut() {
            unsafe { std::ptr::write_volatile(b, 0) }
        }
        self.len = 0;
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
        unsafe {
            libc::munlock(self.bytes.0.as_ptr().cast(), self.bytes.0.len());
        }
    }
}
#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}
#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}
#[repr(C)]
struct Conversation {
    callback: unsafe extern "C" fn(
        c_int,
        *const *const Message,
        *mut *mut Response,
        *mut c_void,
    ) -> c_int,
    data: *mut c_void,
}
#[link(name = "libpam.so.0", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}
const CONV_ERR: c_int = 19;
struct Attempt {
    secret: Secret,
    answered: bool,
}
unsafe extern "C" fn reply(
    n: c_int,
    msg: *const *const Message,
    out: *mut *mut Response,
    data: *mut c_void,
) -> c_int {
    if !(1..=32).contains(&n) || msg.is_null() || out.is_null() || data.is_null() {
        return CONV_ERR;
    }
    let attempt = &mut *data.cast::<Attempt>();
    let mut prompt = None;
    for i in 0..n as usize {
        let m = *msg.add(i);
        if m.is_null() {
            return CONV_ERR;
        }
        match (*m).style {
            1 if !attempt.answered && prompt.is_none() => prompt = Some(i), // PAM_PROMPT_ECHO_OFF
            3 | 4 => (),                                                    // error or information
            _ => return CONV_ERR,
        }
    }
    // PAM takes ownership of the array and its C strings on success.
    let answers = libc::calloc(n as usize, std::mem::size_of::<Response>()).cast::<Response>();
    if answers.is_null() {
        return CONV_ERR;
    }
    if let Some(i) = prompt {
        let value = libc::strdup(attempt.secret.bytes.0.as_ptr().cast());
        if value.is_null() {
            libc::free(answers.cast());
            return CONV_ERR;
        }
        (*answers.add(i)).text = value;
        attempt.answered = true;
        attempt.secret.clear();
    }
    *out = answers;
    0
}
pub fn verify(user: CString, secret: Secret) -> bool {
    if secret.len == 0 {
        return false;
    }
    let mut attempt = Attempt {
        secret,
        answered: false,
    };
    let conv = Conversation {
        callback: reply,
        data: std::ptr::addr_of_mut!(attempt).cast(),
    };
    let mut handle = null_mut();
    unsafe {
        if pam_start(c"swaylock".as_ptr(), user.as_ptr(), &conv, &mut handle) != 0 {
            return false;
        }
        let status = pam_authenticate(handle, 1); // PAM_DISALLOW_NULL_AUTHTOK
        pam_end(handle, status) == 0 && status == 0 && attempt.answered
    }
}

#[test]
fn secret_editing() {
    let mut s = Secret::new();
    s.push('x');
    s.push('あ');
    s.push('\0');
    assert_eq!(s.count(), 2);
    s.backspace();
    assert_eq!(s.text(), "x");
    assert!(s.bytes.0[1..].iter().all(|b| *b == 0));
    s.clear();
    assert_eq!(s.count(), 0);
    assert!(s.bytes.0.iter().all(|b| *b == 0));
}
