class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.12.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.1/nifrs-v0.12.1-aarch64-apple-darwin.tar.gz"
      sha256 "5cbfcdbfca0902dd0cb8e646da4cf7f22b0765da33e8a2c27b87edc22f0db4d1"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.1/nifrs-v0.12.1-x86_64-apple-darwin.tar.gz"
      sha256 "2496df4add10b0b68d6e867f553d902c37700e2849637789e561ac283607733e"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.1/nifrs-v0.12.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "da27015249143cac4848ce360b4cc273222c7eda39857556bbd6a3b20a314a6b"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.1/nifrs-v0.12.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "49aeea3ad3d7cbd3e7f2e3cb5f1109ae048dd0966e368fdcf6b8fd942f13ceeb"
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
