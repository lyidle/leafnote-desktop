// Native Linux packages. Only the named build artifacts enter staging.
import { execFileSync } from 'node:child_process'
import { copyFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, lstatSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const product = 'leafnote'
const display = 'LeafNote'
const packageName = product + '-desktop'
const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
process.chdir(root)
const options = { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore','pipe','inherit'] }
const run = (cmd, args, extra = {}) => execFileSync(cmd, args, { ...options, ...extra }).trim()
const host = run('rustc', ['-vV']).match(/^host: (.+)$/m)?.[1]
if (!/^(aarch64|x86_64)-unknown-linux-gnu$/.test(host)) throw new Error('Build on x86_64 or aarch64 glibc Linux')
const arch = host.startsWith('aarch64') ? 'arm64' : 'amd64'
const version = readFileSync('Cargo.toml','utf8').match(/^version = "([0-9.]+)"/m)[1]
const dest = join(root, 'dist')
mkdirSync(dest,{recursive:true})
if (lstatSync(dest).isSymbolicLink()) throw new Error('Refusing a redirected output directory')
const work = mkdtempSync(join(tmpdir(),product+'-package-'))
const deb = join(work, 'debian', packageName)
const stem = display+'-Linux-'+arch
function install(input, output, mode=0o644) {
    mkdirSync(dirname(output), {recursive:true})
    if (existsSync(output) && !lstatSync(output).isFile()) throw new Error('Invalid output: '+output)
    copyFileSync(input,output)
    chmodSync(output,mode)
}

try {

    const output = run('cargo',['build','--locked','--release','--target',host,'-p',packageName,
        '--bin',product,'--message-format=json-render-diagnostics'])
    const records=output.split('\n').map(line=>JSON.parse(line))
    const artifact=records.find(r=>r.reason==='compiler-artifact' && r.target.name===product && r.executable)
    const binary=artifact?.executable
    const assets=records.find(r=>r.reason==='build-script-executed' && r.package_id===artifact?.package_id)?.out_dir
    if (!binary || !assets) throw new Error('Cargo did not report the application assets')
    const meta=join(deb,'DEBIAN')
    const exec=join(deb,'usr/bin',product)
    install(binary,exec,0o755)
    install(join(assets,'app-linux.png'),join(deb,'usr/share/icons/hicolor/256x256/apps',product+'.png'))
    install('LICENSE',join(deb,'usr/share/doc',packageName,'copyright'))
    install('scripts/package/'+product+'.desktop',join(deb,'usr/share/applications',product+'.desktop'))
    run('desktop-file-validate',[join(deb,'usr/share/applications',product+'.desktop')])
    const fields = [
        'Package: '+packageName, 'Version: '+version, 'Architecture: '+arch,
        'Section: editors','Priority: optional','Maintainer: lyidle <lyidle@users.noreply.github.com>',
        'Description: Markdown editor and sticky notes'
    ]
    writeFileSync(join(work,'debian/control'),'Source: '+product+'\n\n'+fields.join('\n')+'\n')
    mkdirSync(meta)
    const deps=run('dpkg-shlibdeps',['-O','-edebian/'+packageName+'/usr/bin/'+product],{cwd:work}).replace(/^shlibs:Depends=/,'')
    if (!deps || !deps.includes('libc6')) throw new Error('Missing runtime dependencies')
    const packages = deps.split(/,\s*/)
    for (const name of ['libvulkan1', 'libxkbcommon0', 'xdg-utils']) {
        if (!packages.some(item => item.split(/[\s:]/)[0] === name)) packages.push(name)
    }
    fields.push('Depends: '+packages.join(', '),
        'Recommends: mesa-vulkan-drivers, fonts-noto-cjk, curl, zenity',
        'Installed-Size: '+run('du',['-sk',join(deb,'usr')]).split(/\s/)[0])
    writeFileSync(join(meta,'control'),fields.join('\n')+'\n')
    const setup = stem+'.deb'
    run('dpkg-deb',['--root-owner-group','-Zxz','-z9','--build',deb,join(work,setup)])
    if (run('dpkg-deb',['-f',join(work,setup),'Package'])!==packageName) throw new Error('Package mismatch')
    install(join(work,setup),join(dest,setup))
    const portable=join(work,display)
    install(binary,join(portable,product),0o755)
    install('LICENSE',join(portable,'LICENSE'))
    mkdirSync(join(portable,'data'))
    writeFileSync(join(portable,'data/portable.flag'),'1')
    const archive=stem+'-Portable.tar.xz'
    run('tar',['--sort=name','--owner=0','--group=0','--numeric-owner','-cJf',join(work,archive),'-C',work,display],
        {env:{...process.env,XZ_OPT:'-9e -T2'}})
    run('xz',['--test',join(work,archive)])
    install(join(work,archive),join(dest,archive))

    console.log('Verified '+setup+' and '+archive)
} finally {
    if (dirname(work) === tmpdir() && !lstatSync(work).isSymbolicLink()) rmSync(work,{recursive:true})
}
