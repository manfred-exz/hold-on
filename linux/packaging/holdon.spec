Name:           holdon
Version:        %{?pkg_version}%{!?pkg_version:1.1.0}
Release:        1%{?dist}
Summary:        Predictable Play/Pause controller and floating Media Picker for Linux

License:        MIT
URL:            https://github.com/manfred-exz/hold-on
ExclusiveArch:  x86_64

# Built from pre-staged artifacts passed via _sourcedir
AutoReqProv:    yes

%description
HoldOn turns your hardware Play/Pause key into a predictable, focus-friendly
controller for all MPRIS2 media sessions on Linux (Wayland & X11), featuring
single active playback, 2-second continuous-tap source switching, 500ms hold
floating Media Picker with 5 themes, and a dynamic vinyl system tray icon.

%install
install -Dm755 %{_sourcedir}/holdon %{buildroot}%{_bindir}/holdon
install -Dm644 %{_sourcedir}/holdon.desktop %{buildroot}%{_datadir}/applications/holdon.desktop
install -Dm644 %{_sourcedir}/holdon.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/holdon.svg
install -Dm644 %{_sourcedir}/72-holdon-input.rules %{buildroot}%{_udevrulesdir}/72-holdon-input.rules
install -Dm644 %{_sourcedir}/LICENSE %{buildroot}%{_licensedir}/%{name}/LICENSE

%post
if [ -x /usr/bin/udevadm ]; then
    /usr/bin/udevadm control --reload-rules >/dev/null 2>&1 || :
    /usr/bin/udevadm trigger --subsystem-match=input --action=change >/dev/null 2>&1 || :
    /usr/bin/udevadm trigger --name-match=uinput --action=change >/dev/null 2>&1 || :
fi

%postun
if [ "$1" -eq 0 ] && [ -x /usr/bin/udevadm ]; then
    /usr/bin/udevadm control --reload-rules >/dev/null 2>&1 || :
    /usr/bin/udevadm trigger --subsystem-match=input --action=change >/dev/null 2>&1 || :
fi

%files
%{_licensedir}/%{name}/LICENSE
%{_bindir}/holdon
%{_datadir}/applications/holdon.desktop
%{_datadir}/icons/hicolor/scalable/apps/holdon.svg
%{_udevrulesdir}/72-holdon-input.rules

%changelog
* Wed Dec 16 2026 HoldOn Contributors - 1.1.0-1
- Add native Linux support (MPRIS2, 5 HUD themes, SNI tray, instant evdev uaccess setup)
