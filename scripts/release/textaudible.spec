# Packs the files of the .deb into an rpm, so both packages hold exactly the
# same build. Tauri's own rpm writer took over 30 minutes to compress the
# 325 MB model with any codec; rpmbuild's multi-threaded zstd takes about one.
#
# The files are already built and laid out; this only packs them.

%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%define _binary_payload w10T0.zstdio

Name:           textaudible
Version:        %{version}
Release:        1
Summary:        Offline text to speech for content creators
License:        LicenseRef-Proprietary
URL:            https://github.com/2musime/textaudible
Vendor:         David TUMUSIME
Packager:       David TUMUSIME <tumusimedavid14@gmail.com>
# The binary needs glibc 2.39 (built on Ubuntu 24.04, SRS R-15). Saying so
# makes dnf refuse on older systems instead of installing an app that cannot
# start.
Requires:       glibc >= 2.39
Requires:       libwebkit2gtk-4.1.so.0()(64bit)
Requires:       libgtk-3.so.0()(64bit)
AutoReqProv:    no

%description
Turns written scripts into spoken audio entirely on your own computer. Choose
1, 3 or 5 minutes or the full text, see how long the speech will be before you
make it, and save one file or a file per line. No network connection, no
accounts, no per-character billing.

%install
cp -a %{staged}/usr %{buildroot}/

%files
/usr/bin/textaudible-app
/usr/lib/Textaudible
/usr/share/applications/Textaudible.desktop
/usr/share/icons/hicolor/*/apps/textaudible-app.png
/usr/share/metainfo/io.github.2musime.textaudible.metainfo.xml
