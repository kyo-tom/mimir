"""
SSH key management for the code Q&A agent.

Keys are stored in .ssh/ inside the project directory:
  .ssh/id_ed25519      private key
  .ssh/id_ed25519.pub  public key

On first run the key pair is generated and the public key is printed.
On subsequent runs the existing keys are reused silently.
"""
import os
import stat
import subprocess
from pathlib import Path

# Project root: src/mimir/ → src/ → project root
ROOT_DIR = Path(__file__).parent.parent.parent
SSH_DIR = ROOT_DIR / ".ssh"
PRIVATE_KEY = SSH_DIR / "id_ed25519"
PUBLIC_KEY = SSH_DIR / "id_ed25519.pub"

# GIT_SSH_COMMAND value — tells git to use our key and skip host key checking
GIT_SSH_COMMAND = (
    f"ssh -i {PRIVATE_KEY} "
    f"-o StrictHostKeyChecking=no "
    f"-o UserKnownHostsFile=/dev/null"
)


def setup() -> None:
    """Generate SSH key pair if it doesn't exist, print public key on first run."""
    SSH_DIR.mkdir(mode=0o700, exist_ok=True)

    if PRIVATE_KEY.exists():
        # Keys already exist — nothing to do
        return

    # Generate ed25519 key pair (no passphrase)
    result = subprocess.run(
        [
            "ssh-keygen",
            "-t", "ed25519",
            "-f", str(PRIVATE_KEY),
            "-N", "",           # no passphrase
            "-C", "mimir",
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"ssh-keygen failed: {result.stderr.strip()}")

    # Ensure private key permissions are 600
    PRIVATE_KEY.chmod(stat.S_IRUSR | stat.S_IWUSR)

    pub = PUBLIC_KEY.read_text().strip()
    print("\n" + "=" * 60)
    print("SSH 公钥已生成，请将以下内容添加到 GitLab:")
    print("  GitLab → 右上角头像 → Preferences → SSH Keys")
    print("=" * 60)
    print(pub)
    print("=" * 60 + "\n")


def get_env() -> dict[str, str]:
    """Return env vars that should be injected into git subprocess calls."""
    return {"GIT_SSH_COMMAND": GIT_SSH_COMMAND}
