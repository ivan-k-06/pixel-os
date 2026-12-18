#!/usr/bin/env python3
"""Build all native targets and a partitioned FAT16 boot disk; no mount/root required."""
from pathlib import Path
import subprocess, struct, hashlib
ROOT=Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
def run(*args): subprocess.run(args,cwd=ROOT,check=True)
def disk(files,output):
    sector=512; start=2048; total=131072; count=total-start; spc=4; reserved=1; roots=512; root_sectors=32; fat_sectors=1
    while True:
        clusters=(count-reserved-root_sectors-2*fat_sectors)//spc
        needed=((clusters+2)*2+511)//512
        if needed==fat_sectors: break
        fat_sectors=needed
    assert 4085<=clusters<65525
    b=bytearray(total*sector)
    b[446:462]=struct.pack('<B3sB3sII',0x80,b'\0\x02\0',0xef,b'\xfe\xff\xff',start,count)
    b[510:512]=b'\x55\xaa'
    base=start*sector
    boot=bytearray(512);boot[:3]=b'\xeb\x3c\x90';boot[3:11]=b'PIXEL OS'
    struct.pack_into('<HBHBHHBHHHII',boot,11,512,spc,reserved,2,roots,0,0xf8,fat_sectors,63,255,start,count)
    boot[36]=0x80;boot[38]=0x29;struct.pack_into('<I',boot,39,0x5049584c);boot[43:54]=b'PIXEL OS   ';boot[54:62]=b'FAT16   ';boot[510:]=b'\x55\xaa'
    b[base:base+512]=boot
    fat=bytearray(fat_sectors*512);struct.pack_into('<HH',fat,0,0xfff8,0xffff)
    root=base+(reserved+2*fat_sectors)*512; data=root+root_sectors*512
    next_cluster=2
    def allocate(content):
        nonlocal next_cluster
        n=max(1,(len(content)+spc*512-1)//(spc*512)); first=next_cluster
        assert first+n<clusters+2
        for i in range(n):struct.pack_into('<H',fat,(first+i)*2,0xffff if i==n-1 else first+i+1)
        off=data+(first-2)*spc*512;b[off:off+len(content)]=content;next_cluster+=n;return first
    def entry(name,attr,cluster,size=0):
        e=bytearray(32);e[:11]=name.encode('ascii');e[11]=attr;struct.pack_into('<H',e,26,cluster);struct.pack_into('<I',e,28,size);return e
    efi=allocate(bytes(2048));boot_dir=allocate(bytes(2048));apps=allocate(bytes(2048))
    system=allocate(bytes(2048)); docs=allocate(bytes(2048))
    settings=bytearray(512); settings[:4]=b'PXL2'; settings[7]=0xa5
    guide=b'PIXEL OS 0.1\n\nBOOT DISK / FAT16\n\nAPPS HOLDS THE NATIVE SNAKE AND PONG BINARIES.\nSETTINGS ARE SAVED IN SYSTEM/SETTINGS.BIN.\n\nPRESS ESC TO RETURN TO THE FILE LIST.'
    config=allocate(settings); guide_cluster=allocate(guide)
    root_entries=b''.join(entry(name,16,cluster) for name,cluster in [
        ('DOCS       ',docs),('APPS       ',apps),('EFI        ',efi),('SYSTEM     ',system)])
    b[root:root+len(root_entries)]=root_entries
    def directory(cluster,parent,entries):
        content=entry('.          ',16,cluster)+entry('..         ',16,parent)+b''.join(entries)
        off=data+(cluster-2)*2048;b[off:off+len(content)]=content
    app_entries=[];boot_entries=[]
    for name,p in files.items():
        content=Path(p).read_bytes();cluster=allocate(content);stem,ext=name.split('.')
        e=entry(stem.ljust(8)+ext.ljust(3),32,cluster,len(content))
        (boot_entries if name=='BOOTX64.EFI' else app_entries).append(e)
    directory(efi,0,[entry('BOOT       ',16,boot_dir)])
    directory(boot_dir,efi,boot_entries);directory(apps,0,app_entries)
    directory(docs,0,[entry('GUIDE   TXT',32,guide_cluster,len(guide))])
    directory(system,0,[entry('SETTINGSBIN',32,config,len(settings))])
    for i in range(2):off=base+(reserved+i*fat_sectors)*512;b[off:off+len(fat)]=fat
    output.write_bytes(b)
def main():
    BUILD.mkdir(exist_ok=True)
    run('cargo','build','--locked','--release','-p','pixel-kernel','--target','x86_64-unknown-uefi')
    for app in ('snake','pong'):
        run('cargo','rustc','--locked','--release','-p',app,'--target','x86_64-unknown-none','--','-C','relocation-model=static','-C',f'link-arg=-T{ROOT / "apps/app.ld"}','-C','link-arg=--no-pie')
    files={'BOOTX64.EFI':ROOT/'target/x86_64-unknown-uefi/release/pixel-kernel.efi', 'SNAKE.ELF':ROOT/'target/x86_64-unknown-none/release/snake','PONG.ELF':ROOT/'target/x86_64-unknown-none/release/pong'}
    import shutil
    for name,p in files.items():shutil.copyfile(p,BUILD/name)
    disk(files,BUILD/'pixel-os.img')
    lines=[]
    for name in ('pixel-os.img',*files):lines.append(hashlib.sha256((BUILD/name).read_bytes()).hexdigest()+'  '+name)
    (BUILD/'SHA256SUMS').write_text('\n'.join(lines)+'\n')
    print('Ready:',BUILD/'pixel-os.img')
if __name__=='__main__':main()
