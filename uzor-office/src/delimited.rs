//! Bounded UTF-8 table intake. Values are always literal strings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error { Delimiter, Syntax(usize), Columns(usize), Rows }

/// Parse a rectangular table with doubled quotes, embedded line breaks,
/// optional UTF-8 BOM, LF and CRLF. Locations count logical records from one.
pub fn rows(text:&str, delimiter:char, columns:usize, limit:usize) -> Result<Vec<Vec<String>>, Error> {
    if columns==0 || matches!(delimiter,'\r'|'\n'|'"'|'\0') {return Err(Error::Delimiter);}
    let mut chars=text.trim_start_matches('\u{feff}').chars().peekable();
    let mut table=vec![];
    while chars.peek().is_some() {
        let n=table.len()+1;
        if n>limit {return Err(Error::Rows);}
        let mut row=vec![];
        loop {
            let mut field=String::new();
            if chars.next_if_eq(&'"').is_some() {
                loop {
                    match chars.next() {
                        Some('"') if chars.next_if_eq(&'"').is_some()=>field.push('"'),
                        Some('"')=>break,
                        Some(c)=>field.push(c),
                        None=>return Err(Error::Syntax(n)),
                    }
                }
            } else {
                while let Some(c)=chars.next_if(|&c|c!=delimiter && c!='\r' && c!='\n') {
                    if c=='"' {return Err(Error::Syntax(n));}
                    field.push(c);
                }
            }
            row.push(field);
            if row.len()>columns {return Err(Error::Columns(n));}
            match chars.next() {
                Some(c) if c==delimiter=>continue,
                None|Some('\n')=>break,
                Some('\r') if chars.next_if_eq(&'\n').is_some()=>break,
                _=>return Err(Error::Syntax(n)),
            }
        }
        if row.len()!=columns {return Err(Error::Columns(n));}
        table.push(row);
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_fields_and_limits() {
        let t=rows("\u{feff}a;\"b;\n\"\"ok\"\"\"\r\nc;=10\n",';',2,2).unwrap();
        assert_eq!(t[0][1],"b;\n\"ok\"");
        assert_eq!(t[1][1],"=10");
        assert_eq!(rows("a;\"x",';',2,1),Err(Error::Syntax(1)));
        assert_eq!(rows("a;b;c",';',2,1),Err(Error::Columns(1)));
        assert_eq!(rows("a;b\nc;d",';',2,1),Err(Error::Rows));
    }
}
