//! Folders whose files nobody looks for: NTFS's own, which are left out of the
//! index, and quiet ones, which are in it but whose changes are not followed.
//! Without the quiet ones the service would never rest: temporary files,
//! browser caches and logs change all the time, and so does its own index.

use memchr::memchr_iter;

use crate::text;

const METADATA: [&str; 3] = [r"\$Recycle.Bin\", r"\System Volume Information\", r"\$Extend\"];

const QUIET: [&str; 29] = [
    r"\Windows\Temp\",
    r"\Windows\Prefetch\",
    r"\Windows\Logs\",
    r"\Windows\SoftwareDistribution\",
    r"\Windows\ServiceProfiles\",
    r"\Windows\System32\LogFiles\",
    r"\Windows\System32\config\",
    r"\Windows\System32\sru\",
    r"\ProgramData\Microsoft\Windows\WER\",
    r"\ProgramData\Microsoft\Windows Defender\",
    r"\ProgramData\Microsoft\Search\",
    r"\AppData\Local\Temp\",
    r"\AppData\Local\Microsoft\Windows\INetCache\",
    r"\AppData\Local\Microsoft\Windows\Explorer\",
    r"\AppData\Local\Packages\",
    r"\AppData\Local\Google\Chrome\User Data\",
    r"\AppData\Local\Microsoft\Edge\User Data\",
    r"\AppData\Local\BraveSoftware\",
    r"\AppData\Local\Mozilla\Firefox\Profiles\",
    r"\AppData\Roaming\Mozilla\Firefox\Profiles\",
    r"\AppData\Roaming\zen\Profiles\",
    r"\AppData\Local\zen\Profiles\",
    r"\AppData\Roaming\discord\",
    r"\AppData\Roaming\Microsoft\Windows\Recent\CustomDestinations\",
    r"\AppData\Roaming\Code\",
    r"\AppData\Local\D3DSCache\",
    r"\AppData\Local\NVIDIA\",
    r"\AppData\Local\Roblox\rbx-storage\",
    r"\.claude\session-env\",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Normal,
    Quiet,
    Metadata,
}

pub struct FolderRules {
    metadata: Vec<String>,
    quiet: Vec<String>,
    /// The service's own folder, which is quiet too.
    own: Option<String>,
}

impl FolderRules {
    pub fn new(own: Option<&str>) -> Self {
        let folded = |parts: &[&str]| parts.iter().map(|part| text::fold(part)).collect();
        Self { metadata: folded(&METADATA), quiet: folded(&QUIET), own: own.map(folded_folder) }
    }

    pub fn kind(&self, folder: &str) -> Kind {
        let folder = folded_folder(folder);

        // Every part begins with a backslash, so only those places can match.
        let holds = |parts: &[String]| {
            memchr_iter(b'\\', folder.as_bytes())
                .any(|at| parts.iter().any(|part| folder[at..].starts_with(part.as_str())))
        };

        if holds(&self.metadata) {
            Kind::Metadata
        } else if self.own.as_ref().is_some_and(|own| folder.starts_with(own.as_str())) || holds(&self.quiet)
        {
            Kind::Quiet
        } else {
            Kind::Normal
        }
    }
}

fn folded_folder(folder: &str) -> String {
    let mut folded = text::fold(folder);

    if !folded.ends_with('\\') {
        folded.push('\\');
    }

    folded
}
