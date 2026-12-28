use super::*;

impl Compiler {
    pub(super) fn nodes(&mut self, nodes: &mut [Node]) -> Result<()> {
        for n in nodes {
            if matches!(n.node_type, NodeType::DynamicText | NodeType::RawHtml) {
                self.template_expr(&mut n.content, false)?;
            }
            if let Some(condition) = &mut n.condition
                && let Ok(expr) = Expr::parse(condition.trim(), "<if>")
            {
                *condition = self.truth(&expr)?;
            }
            for v in [&mut n.collection, &mut n.key_name, &mut n.await_expr]
                .into_iter()
                .flatten()
            {
                self.template_expr(v, false)?;
            }
            for a in &mut n.attributes {
                if let Some(s) = a.value.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                    let mut v = s.to_owned();
                    self.template_expr(&mut v, false)?;
                    a.value = format!("{{{v}}}");
                }
            }
            for ev in &mut n.events {
                self.template_expr(&mut ev.expression, true)?;
            }
            self.nodes(&mut n.children)?;
            self.nodes(&mut n.consequent)?;
            self.nodes(&mut n.alternate)?;
        }
        Ok(())
    }
    fn template_expr(&mut self, value: &mut String, event: bool) -> Result<()> {
        let src = value.trim();
        if src
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
            && !matches!(src, "None" | "True" | "False")
        {
            return Ok(());
        }
        if let Ok(expr) = Expr::parse(src, "<template>") {
            *value = self.expr(&expr)?;
        } else if event
            && let Ok(stmts) = ast::Suite::parse(src, "<event>")
            && let [Stmt::Assign(_) | Stmt::AugAssign(_)] = stmts.as_slice()
        {
            let mut js = String::new();
            self.body(&stmts, &mut js)?;
            *value = js.trim_end_matches([';', '\n']).to_owned();
        }
        Ok(())
    }
}
