#!/usr/bin/env python3
from pathlib import Path
import subprocess
root=Path(__file__).resolve().parents[1]
checks=[['cargo','fmt','--all','--','--check'],['cargo','test','--locked'],['cargo','clippy','--all-targets','--','-D','warnings'],['cargo','clippy','-p','pixel-kernel','--target','x86_64-unknown-uefi','--','-D','warnings'],['cargo','clippy','-p','snake','-p','pong','--target','x86_64-unknown-none','--','-D','warnings']]
for command in checks:subprocess.run(command,cwd=root,check=True)
