/// Classic sudo's translated default prompts, split at the login placeholder.
const CLASSIC: &[(&str, &str)] = &[
    ("[sudo] password for ", ":"),
    ("[sudo] Passwort für ", ":"),
    ("[sudo] contraseña para ", ":"),
    ("[sudo] senha para ", ":"),
    ("[sudo] пароль для ", ":"),
    ("[sudo] ", " 的密码："),
    ("[sudo] ", " 的密碼："),
    ("[sudo] ", " のパスワード:"),
    ("[sudo] گذرواژهٔ ", ":"),
];

/// What Linux-PAM calls the account's own password, in each language it has. sudo-rs passes on whatever PAM asks for, so
/// anything else may be a one-time code, a new password or another account's password.
const PAM_PASSWORD: &[&str] = &[
    "Password", "Adgangskode", "Awal n uɛeddi", "Contrasenya", "Contraseña", "Contrasigno", "Focal faire", "Geslo",
    "Hasło", "Heslo", "Iphasiwedi", "Jelszó", "Kata Sandi", "Lozinka", "Lösenord", "Mot de passe", "Mật khẩu",
    "Palavra-passe", "Parola", "Parole", "Parool", "Pasahitza", "Passord", "Passwort", "Pasvorto", "Salasana",
    "Senha", "Slaptažodis", "Wachtwoord", "Şifrə", "Κωδικός πρόσβασης", "Лозинка", "Парола", "Пароль", "ססמה",
    "كلمة السر", "गुप्तशब्द", "शब्दकूट", "গুপ্তশব্দ", "পাসওয়ার্ড", "ਪਾਸਵਰਡ", "પાસવર્ડ", "ପ୍ରବେଶ ସଙ୍କେତ",
    "கடவுச்சொல்", "సంకేతపదము", "ಗುಪ್ತಪದ", "അടയാളവാക്ക്", "රහස්පදය", "პაროლი", "パスワード", "密码", "密碼", "비밀번호",
];

#[derive(Clone, Copy)]
pub(super) enum Prompt {
    Classic,
    SudoRs,
}

impl Prompt {
    pub(super) fn detect(line: &str, login: &str) -> Option<Self> {
        let line = line.strip_suffix(' ').unwrap_or(line);
        if !line.ends_with([':', '：']) {
            return None;
        }
        if let Some(message) = line.strip_prefix("[sudo: authenticate] ") {
            let label = message.strip_suffix([':', '：'])?;
            if PAM_PASSWORD.contains(&label.trim_end()) {
                return Some(Self::SudoRs);
            }
        }
        if !login.is_empty()
            && CLASSIC.iter().any(|(prefix, suffix)| {
                line.strip_prefix(prefix).and_then(|tail| tail.strip_suffix(suffix)) == Some(login)
            })
        {
            return Some(Self::Classic);
        }
        None
    }
}
