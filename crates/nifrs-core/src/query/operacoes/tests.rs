use super::*;
use rusqlite::Connection;

fn database(extra: &str) -> Database {
    let c = Connection::open_in_memory().unwrap();
    crate::schema::init_schema(&c).unwrap();
    c.execute_batch(extra).unwrap();
    Database::from_connection(c, ":memory:".into()).unwrap()
}

#[test]
fn separates_project_values_from_participants_and_protects_free_text() {
    let db=database("
        INSERT INTO pt2030_operacoes
            (codigo_operacao,nome,aviso_codigo,programa,nota_candidatura,fundo_aprovado,fundo_executado,fundo_pago,data_inicio_prevista)
            VALUES('P-FSE+-001','Rede 215123140','MPr-2024-5','P',4.25,100,70,50,'2025-01-05'),
            ('P-FSE+-002','Sem identificação','ACORES2030-2023-5','P',NULL,800,NULL,NULL,NULL);
        INSERT INTO pt2030_entidades(codigo_operacao,nif,designacao,papel,percentagem,valor_contratualizado,fundo_aprovado,fundo_pago)
            VALUES('P-FSE+-001','500100144','A','Beneficiário Principal',60,75,60,35),
                  ('P-FSE+-001','500391670','B 215123140','Outros Beneficiários',0,0,0,NULL),
                  ('P-FSE+-001','215123140','Excluído',NULL,40,50,40,15);
        INSERT INTO fontes_sync(fonte,entidade_oficial,dataset_slug,resource_title,resource_url,
          license,last_modified,sha256,rows_total,rows_kept,rows_filtered_rgpd,orphans,synced_at)
          VALUES('pt2030_operacoes','','','','','','2026-12-15T12:15:00Z','',0,0,0,0,''),
                ('pt2030_entidades','','','','','','2026-12-14T11:35:00Z','',0,0,0,0,'');
    ");
    let p = db.operacao(" P-FSE+-001 ").unwrap().unwrap();
    assert_eq!(p.fonte, FonteOperacao::Pt2030);
    assert_eq!(p.edicao.as_deref(), Some("2026-12-15"));
    assert_eq!(p.edicao_entidades.as_deref(), Some("2026-12-14"));
    assert_eq!(p.nota, Some(4.25));
    assert_eq!(p.inicio_previsto.as_deref(), Some("2025-01-05"));
    assert!(p.inicio.is_none());
    assert_eq!(p.aprovado, Some(100.));
    assert_eq!(p.total_entidades, 2);
    assert_eq!(p.participacoes.len(), 2);
    assert_eq!(p.participacoes[0].aprovado, Some(60.));
    assert_eq!(p.participacoes[1].aprovado, Some(0.));
    assert!(p.participacoes[1].pago.is_none());
    assert!(!serde_json::to_string(&p).unwrap().contains("215123140"));
    let other = db.operacao("P-FSE+-002").unwrap().unwrap();
    assert_eq!(other.aprovado, Some(800.));
    assert_eq!(other.total_entidades, 0);
    assert_eq!(other.aviso_codigo.as_deref(), Some("ACORES2030-2023-5"));
    assert!(!other.beneficiario_identificado);
    assert!(other.designacao.is_none());
    assert!(other.participacoes.is_empty());
    assert!(db.operacao("P-FSE+-00").unwrap().is_none());
}

#[test]
fn prr_groups_installments_by_role_and_keeps_direct_investments() {
    let db=database("
        INSERT INTO prr_projetos(cd_projeto,ds_projeto,cd_investimento,valor_aprovado,valor_pago)
          VALUES('01/C15-i05/2021.P25','Operação','C15-i05',100,55),('C05-i16','Direto','C05-i16',400,NULL);
        INSERT INTO prr_entidades(cd_projeto,nif,ds_entidade,papel_entidade,valor_contratado,valor_pago)
          VALUES('01/C15-i05/2021.P25','500100144','A','Beneficiário Final',25,20),
                ('01/C15-i05/2021.P25','500100144','A','Beneficiário Final',25,20),
                ('01/C15-i05/2021.P25','500100144','A','Fornecedor',90,0),
                ('01/C15-i05/2021.P25','500391670','B','Beneficiário Intermediário',100,NULL);
    ");
    let p = db.operacao("01/C15-i05/2021.P25").unwrap().unwrap();
    assert_eq!(p.aviso_codigo.as_deref(), Some("01/C15-i05/2021"));
    assert_eq!(p.total_entidades, 2);
    assert_eq!(p.participacoes.len(), 3);
    assert_eq!(p.aprovado, Some(100.));
    assert_eq!(p.pago, Some(55.));
    let person = &p.participacoes[0];
    assert_eq!(person.parcelas, 2);
    assert_eq!(person.contratado, Some(50.));
    assert_eq!(person.pago, Some(40.));
    assert_eq!(p.participacoes[1].pago, None);
    assert_eq!(p.participacoes[2].pago, Some(0.));
    assert!(
        db.operacao("C05-i16")
            .unwrap()
            .unwrap()
            .aviso_codigo
            .is_none()
    );
}

#[test]
fn earlier_quotas_require_a_percentage_and_use_the_correct_programme() {
    let db=database("
        INSERT INTO pt2020_operacoes(codigo_operacao,programa_fonte,apoio_aprovado,apoio_executado)
          VALUES('PT-01','PT2020',400,200),('MAR-02','MAR2020',800,250);
        INSERT INTO pt2020_beneficiarios(codigo_operacao,nif,designacao,principal,percentagem)
          VALUES('PT-01','500100144','A',1,20),('PT-01','500391670','B',0,NULL),('MAR-02','500391670','B',1,100);
        INSERT INTO fontes_sync(fonte,entidade_oficial,dataset_slug,resource_title,resource_url,
          license,last_modified,sha256,rows_total,rows_kept,rows_filtered_rgpd,orphans,synced_at)
          VALUES('mar2020_operacoes','','','','','','2026-03-27','',0,0,0,0,''),
                ('pt2020_beneficiarios','','','','','','2026-03-31','',0,0,0,0,'');
    ");
    let p = db.operacao("PT-01").unwrap().unwrap();
    assert_eq!(p.fonte, FonteOperacao::Pt2020);
    assert_eq!(p.edicao_entidades.as_deref(), Some("2026-03-31"));
    assert!(p.quotas_estimadas);
    assert_eq!(p.aprovado, Some(400.));
    assert_eq!(p.participacoes[0].aprovado, Some(80.));
    assert_eq!(p.participacoes[0].executado, Some(40.));
    assert!(p.participacoes[1].aprovado.is_none());
    let mar = db.operacao("MAR-02").unwrap().unwrap();
    assert_eq!(mar.fonte, FonteOperacao::Mar2020);
    assert_eq!(mar.edicao_entidades.as_deref(), Some("2026-03-27"));
    assert_eq!(mar.edicao_entidades, mar.edicao);
    assert!(mar.quotas_estimadas);
}

#[test]
fn exact_codes_partial_editions_and_ambiguous_source() {
    let db = database(
        "
        DROP TABLE pt2030_entidades;
        DROP TABLE pt2030_operacoes;
        CREATE TABLE pt2030_operacoes(codigo_operacao TEXT PRIMARY KEY, nome TEXT);
        INSERT INTO pt2030_operacoes VALUES('A-1','Antiga'),('A-2','Outra');
        INSERT INTO prr_projetos(cd_projeto) VALUES('A-2');
    ",
    );
    let item = db.operacao("A-1").unwrap().unwrap();
    assert!(item.aprovado.is_none());
    assert!(item.participacoes.is_empty());
    assert!(item.designacao.is_none());
    assert!(
        db.operacao("A-2")
            .unwrap_err()
            .to_string()
            .contains("diferentes")
    );
    for code in [
        "",
        "123456789",
        "/A1",
        "A1/../B2",
        "Q-1%",
        "A-1' OR TRUE",
        "A-1\nB-1",
    ] {
        assert!(db.operacao(code).is_err(), "{code}");
    }
    assert!(codigo_operacao("1.ª 01/C01-i01/2021.P5").is_some());
}
