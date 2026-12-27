-- A API limita os rankings a 200 posições. Guardar apenas os dois tops globais.
-- Qualquer edição posterior das subvenções reativa a consulta direta.
CREATE TABLE IF NOT EXISTS igf_top (
    concedidas INTEGER NOT NULL,
    nif TEXT NOT NULL,
    registos INTEGER NOT NULL,
    valor REAL NOT NULL,
    PRIMARY KEY (concedidas, nif)
) WITHOUT ROWID;
DELETE FROM igf_top;
INSERT INTO igf_top
SELECT 0, nif_beneficiario, COUNT(*), COALESCE(SUM(valor), 0.0)
FROM subvencoes WHERE nif_beneficiario IS NOT NULL
GROUP BY nif_beneficiario ORDER BY 4 DESC, 2 ASC LIMIT 200;
INSERT INTO igf_top
SELECT 1, nif_concedente, COUNT(*), COALESCE(SUM(valor), 0.0)
FROM subvencoes WHERE nif_concedente IS NOT NULL
GROUP BY nif_concedente ORDER BY 4 DESC, 2 ASC LIMIT 200;
CREATE TRIGGER IF NOT EXISTS igf_top_insert AFTER INSERT ON subvencoes BEGIN DELETE FROM igf_top; END;
CREATE TRIGGER IF NOT EXISTS igf_top_update AFTER UPDATE ON subvencoes BEGIN DELETE FROM igf_top; END;
CREATE TRIGGER IF NOT EXISTS igf_top_delete AFTER DELETE ON subvencoes BEGIN DELETE FROM igf_top; END;
