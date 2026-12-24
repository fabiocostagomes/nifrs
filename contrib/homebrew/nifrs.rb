class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.4.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-aarch64-apple-darwin.tar.gz"
      sha256 "a8491abd639139608c19310f40aaa36679eff42d26d9039fe2a0638bda7db12d"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-x86_64-apple-darwin.tar.gz"
      sha256 "0ea36eec42456a1bf1b23033221b3930b0986d226b6a963d9f3c52a2b3eb8c60"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "52fc22bc14eb2b7ea6daceedbb0a6e6fa417402d7858e283cb9227e6e9414d80"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "d8cc32c098493bce8ce737d6f59961961110df8294210045217b43ca3a6c7a5f"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
