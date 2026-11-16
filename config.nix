  environment.systemPackages = with pkgs; [
    # package penting & jalan di terminal
    vim hyfetch kitty git wget fastfetch curl htop os-prober tree pciutils usbutils python3 screen minicom picocom tio
    # Google Antigravity
    antigravity-ide-fhs
    # Niri utilities	
    fuzzel
    xwayland-satellite
    wl-clipboard
    swayidle
    swaylock
    libnotify
    alacritty
    # Kde :
    kdePackages.dolphin
    kdePackages.gwenview
    kdePackages.konsole
    # SDDM theme
    sddm-astronaut
    # produktif:
    firefox
    arduino-ide
    # Do not forget to add an editor to edit configuration.nix! The Nano editor is also installed by default.
  ];