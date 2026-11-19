// 从已构建的本地应用制作分发包；不携带开发实例的环境变量与状态。
import {cpSync,existsSync,mkdirSync,symlinkSync,rmSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {readFileSync} from 'node:fs';
const identity = process.env.MACOS_SIGNING_IDENTITY?.trim();
const notaryProfile = process.env.MACOS_NOTARY_PROFILE?.trim();
if (!identity?.startsWith('Developer ID Application: ') || !notaryProfile) {
  throw Error('分发包需要 MACOS_SIGNING_IDENTITY（Developer ID Application）和 MACOS_NOTARY_PROFILE。');
}

const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const version=JSON.parse(readFileSync(path.join(root,'apps/codex-plus-manager/package.json'),'utf8')).version;
const bundle=path.join(root,'dist/local-build/Codex++.app');
const arch=execFileSync('lipo',['-archs',path.join(bundle,'Contents/MacOS/CodexPlusPlus')],{encoding:'utf8'}).trim();
const target=arch==='arm64'?'arm64':arch==='x86_64'?'x64':arch.includes('arm64')&&arch.includes('x86_64')?'universal':null;
if(!target)throw Error('无法识别安装包架构');
const releaseDirectory=path.join(root,'dist/fastaiapi-release',version);
const directory=path.join(root,'dist','.macos-package-staging',version,`macos-${target}`);
if(existsSync(path.join(releaseDirectory,`CodexPlusPlus-${version}-macos-${target}.dmg`)))throw Error(`发布包已存在，请保留现有产物后使用新版本：${releaseDirectory}`);
mkdirSync(releaseDirectory,{recursive:true});
rmSync(directory,{recursive:true,force:true});
mkdirSync(directory,{recursive:true});
const app=path.join(directory,'Codex++.app');cpSync(bundle,app,{recursive:true,verbatimSymlinks:true});
const plist=path.join(app,'Contents/Info.plist');
try{execFileSync('/usr/libexec/PlistBuddy',['-c','Delete :LSEnvironment',plist],{stdio:'pipe'});}catch(error){if(!String(error.stderr).includes('Does Not Exist'))throw error;}
for(const key of ['CFBundleVersion','CFBundleShortVersionString'])execFileSync('/usr/libexec/PlistBuddy',['-c',`Set :${key} ${version}`,plist]);
// 开发 bundle 被 relaunch-local.mjs 标成了「Codex++ DEV」并给图标加了橙色角标，发行包必须还原。
for(const key of ['CFBundleName','CFBundleDisplayName'])try{execFileSync('/usr/libexec/PlistBuddy',['-c',`Set :${key} Codex++`,plist],{stdio:'pipe'});}catch{execFileSync('/usr/libexec/PlistBuddy',['-c',`Add :${key} string Codex++`,plist]);}
const devBadge=path.join(app,'Contents/Resources/.dev-badge');
if(existsSync(devBadge)){
  let iconName='AppIcon.icns';
  try{iconName=execFileSync('/usr/libexec/PlistBuddy',['-c','Print :CFBundleIconFile',plist],{encoding:'utf8'}).trim()||iconName;}catch{}
  if(!iconName.endsWith('.icns'))iconName+='.icns';
  const source=path.join(root,'apps/codex-plus-manager/src-tauri/icons/icon-macos.png');
  const iconset=path.join(root,'dist','.macos-package-staging','release-icon.iconset');
  rmSync(iconset,{recursive:true,force:true});mkdirSync(iconset,{recursive:true});
  for(const [name,size] of [['icon_16x16',16],['icon_16x16@2x',32],['icon_32x32',32],['icon_32x32@2x',64],['icon_128x128',128],['icon_128x128@2x',256],['icon_256x256',256],['icon_256x256@2x',512],['icon_512x512',512],['icon_512x512@2x',1024]])execFileSync('sips',['-z',String(size),String(size),source,'--out',path.join(iconset,`${name}.png`)],{stdio:'ignore'});
  execFileSync('iconutil',['-c','icns',iconset,'-o',path.join(app,'Contents/Resources',iconName)],{stdio:'inherit'});
  rmSync(iconset,{recursive:true,force:true});rmSync(devBadge,{force:true});
}
execFileSync('codesign', ['--force', '--options', 'runtime', '--timestamp', '--sign', identity, app], {stdio:'inherit'});
execFileSync('codesign', ['--verify', '--deep', '--strict', app], {stdio:'inherit'});
symlinkSync('/Applications',path.join(directory,'Applications'));
const dmg=path.join(releaseDirectory,`CodexPlusPlus-${version}-macos-${target}.dmg`);
execFileSync('hdiutil',['create','-volname','FastAiApi Codex++','-srcfolder',directory,'-format','UDZO',dmg],{stdio:'inherit'});
rmSync(path.join(root,'dist','.macos-package-staging'),{recursive:true,force:true});
execFileSync('codesign', ['--force', '--timestamp', '--sign', identity, dmg], {stdio:'inherit'});
const submission = JSON.parse(execFileSync('xcrun', [
  'notarytool', 'submit', dmg, '--keychain-profile', notaryProfile, '--wait', '--output-format', 'json',
], {encoding:'utf8'}));
if (submission.status !== 'Accepted') {
  throw Error(`Apple 公证未通过，提交 ID：${submission.id ?? '未知'}`);
}
execFileSync('xcrun', ['stapler', 'staple', dmg], {stdio:'inherit'});
execFileSync('xcrun', ['stapler', 'validate', dmg], {stdio:'inherit'});
execFileSync('spctl', ['--assess', '--type', 'open', '--context', 'context:primary-signature', dmg], {stdio:'inherit'});
console.log(`已签名、公证并通过 Gatekeeper 验证的分发包：${dmg}`);
