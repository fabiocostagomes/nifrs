class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.15.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.0/nifrs-v0.15.0-aarch64-apple-darwin.tar.gz"
      sha256 "3a9f75c94fcc472077aee0a10a8d5baa7703bcb7e389566ea4528d753030c4c9"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.0/nifrs-v0.15.0-x86_64-apple-darwin.tar.gz"
      sha256 "f4c5aff7b7b9e779905ad46d0fdea3b9b72374885ed498b1a147b2340f4c1804"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.0/nifrs-v0.15.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "260353654f12e74acba97618fbdadc4febf45516ec33d43a9728841cdd0724cb"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.0/nifrs-v0.15.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "3d805075f4b7435a9f3475a39b75883c69fba0a139855451f2c0b696eeca4dfb"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md", "DM-SANS-OFL.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
