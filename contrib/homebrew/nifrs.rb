class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.18.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.18.0/nifrs-v0.18.0-aarch64-apple-darwin.tar.gz"
      sha256 "b32c37a9181563eae5e8758527634beae344b921a86fbefc5ae784451b4c950c"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.18.0/nifrs-v0.18.0-x86_64-apple-darwin.tar.gz"
      sha256 "f46969530f705d9ede0059fef0950868e52304cf15631e9f8e6ba5421355f486"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.18.0/nifrs-v0.18.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "5960339cc38d5601129a85dd9a605a82d36610714caa3f85d6c72d9a30afbb48"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.18.0/nifrs-v0.18.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "46173b3444150e4506a220850dcafab140df7a4a5589a58e20ebfe46db12a1e8"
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
