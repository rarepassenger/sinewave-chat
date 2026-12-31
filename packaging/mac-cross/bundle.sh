set -e
O=/tmp/xb/out; rm -rf $O; A=$O/dmg/Sinewave.app/Contents; mkdir -p $A/MacOS $A/Resources
cp /tmp/mactarget/aarch64-apple-darwin/release/sinewave $A/MacOS/sinewave 2>/dev/null || cp /tmp/mactarget/aarch64-apple-darwin/release/burrow $A/MacOS/sinewave
chmod 755 $A/MacOS/sinewave
cp ~/burrow/src-tauri/icons/icon.icns $A/Resources/icon.icns
cat > $A/Info.plist <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleDisplayName</key><string>Sinewave</string>
  <key>CFBundleExecutable</key><string>sinewave</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundleIdentifier</key><string>chat.burrow.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Sinewave</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.4.3</string>
  <key>CFBundleVersion</key><string>0.4.3</string>
  <key>CSResourcesFileMode</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.social-networking</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSRequiresCarbon</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
P
sed -i '/CSResourcesFileMode/d;/LSRequiresCarbon/d' $A/Info.plist
rcodesign=/tmp/xt2/bin/rcodesign
$rcodesign sign $O/dmg/Sinewave.app 2>&1 | tail -3
ln -s /Applications $O/dmg/Applications
xorrisofs -D -l -V Sinewave -no-pad -R -o $O/raw.iso $O/dmg 2>&1 | tail -1
/tmp/libdmg-hfsplus/b/dmg/dmg $O/raw.iso $O/Sinewave-0.4.3-arm64.dmg | tail -1
(cd $O/dmg && zip -qry $O/Sinewave-0.4.3-arm64.zip Sinewave.app)
ls -la $O
