//! Exact selectors and explicit tolerances. An absent observation never matches null.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule{
    label:String,
    #[serde(rename="in")] group:Option<String>,
    #[serde(default)] by:serde_json::Map<String,Value>,
    at:String,
    #[serde(default,deserialize_with="literal")] is:Option<Value>,
    from:Option<String>,
    #[serde(default)] tolerance:f64,
    #[serde(default)] absent:bool,
    #[serde(default)] count:bool,
}
fn literal<'de,D:serde::Deserializer<'de>>(d:D)->Result<Option<Value>,D::Error>{Value::deserialize(d).map(Some)}
// JSON distinguishes integer and floating representations. Coordinates
// serialized as 39 and 39.0 denote the same point, also inside rectangles.
fn equivalent(a:&Value,b:&Value,tolerance:f64)->bool{
    match (a,b){
        (Value::Array(a),Value::Array(b))=>a.len()==b.len()&&a.iter().zip(b).all(|(l,r)|equivalent(l,r,tolerance)),
        (Value::Object(a),Value::Object(b))=>a.len()==b.len()&&a.iter().all(|(k,l)|b.get(k).is_some_and(|r|equivalent(l,r,tolerance))),
        (Value::Number(a),Value::Number(b))=>{
            if !a.is_f64()&&!b.is_f64()&&tolerance==0.{return a==b}
            a.as_f64().zip(b.as_f64()).is_some_and(|(x,y)|(x-y).abs()<=tolerance)
        }
        _=>a==b,
    }
}
impl Rule{
    pub fn validate(&self)->Result<(),String>{
        if self.label.trim().is_empty()||self.tolerance<0.||!self.tolerance.is_finite()
            ||(!self.at.is_empty()&&!self.at.starts_with('/'))
            ||self.from.as_ref().is_some_and(|s|!s.starts_with("/reference/"))
            ||[self.from.is_some(),self.is.is_some(),self.absent].into_iter().filter(|v|*v).count()!=1
            ||self.group.is_none()&&(!self.by.is_empty()||self.count||self.absent)
            ||self.count&&self.absent||self.group.is_some()&&self.by.is_empty()&&!self.count
            ||(self.absent||self.count)&&!self.at.is_empty(){
            return Err(format!("invalid check {}",self.label))
        }
        Ok(())
    }
    fn resolve<'a>(&self,frame:&'a Value)->Result<(Value,Option<&'a Value>),&'static str>{
        let row=if let Some(group)=&self.group{
            if !matches!(group.as_str(),"targets"|"seams"|"text"|"boxes"|"panels"|"warnings"){return Err("unknown measurement group")}
            let items=frame[group].as_array().ok_or("missing group")?;
            if matches!(group.as_str(),"text"|"boxes")&&frame["omitted"].as_u64().unwrap_or(0)>0&&(self.count||self.absent){
                return Err("partial drawing trace")
            }
            let fields:&[&str]=match group.as_str(){
                "targets"=>&["id","rect","available","aim","center","visible_fraction","duplicate","layer","draggable","cursor"],
                "seams"=>&["id","path","axis","gap","width","paint_px","line","color","draggable","open","side","mode","parent","fold_on_drag","hit","aim","hit_px"],
                "text"=>&["scope","rect","visible","text","font","px","fill","clip_x","ellipsis"],
                "boxes"=>&["scope","rect","visible","radius","fill"],
                "panels"=>&["id","kind","zone","rect","path","tab","parents","depth"],
                _=>&["kind","run","id"]
            };
            if self.by.keys().any(|k|!fields.contains(&k.as_str())){return Err("unknown selector field")}
            let found=items.iter().filter(|item|self.by.iter().all(|(k,v)|item.get(k).is_some_and(|q|equivalent(q,v,0.)))).collect::<Vec<_>>();
            if self.count{return Ok((json!(found.len()),None))}
            if self.absent{return Ok((json!(found.is_empty()),None))}
            match found.as_slice(){[one]=>*one,[]=>return Err("no match"),_=>return Err("ambiguous selector")}
        }else{frame};
        Ok((row.pointer(&self.at).ok_or("missing observation")?.clone(),row.get("rect").or_else(||row.get("line"))))
    }
    pub fn evaluate(&self,frame:&Value)->Value{
        let mut result=json!({"name":self.label,"at":self.at,"status":"incomplete","tolerance":self.tolerance});
        let expected=if let Some(path)=&self.from{
            if frame["reference"].is_null()||frame["reference"]["size"]!=frame["image"]["size"]{
                result["reason"]=json!("reference unavailable or different dimensions");return result
            }
            let Some(v)=frame.pointer(path)else{result["reason"]=json!("missing reference measurement");return result};
            if v.is_null(){result["reason"]=json!("reference feature not detected");return result}
            v
        }else if self.absent{&Value::Bool(true)}else{self.is.as_ref().unwrap()};
        result["expected"]=expected.clone();
        let (actual,bounds)=match self.resolve(frame){Ok(q)=>q,Err(e)=>{result["reason"]=json!(e);return result}};
        if let (Some(a),Some(b))=(actual.as_f64(),expected.as_f64()){
            result["delta"]=json!(a-b);
        }
        let equal=equivalent(&actual,expected,self.tolerance);
        result["status"]=json!(if equal{"pass"}else{"fail"});
        result["actual"]=actual;
        if let Some(b)=bounds{result["rect"]=b.clone();}
        result
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn compares_logical_rectangles_elementwise(){
        let r=json!([39.0,0.0,351.0,844.0]);
        assert!(equivalent(&r,&json!([39,0,351,844]),0.));
        assert!(equivalent(&r,&json!([39.25,0,351,844]),0.25));
        assert!(!equivalent(&r,&json!([39.251,0,351,844]),0.25));
        assert!(!equivalent(&r,&json!([39,0,351]),1000.));
        assert!(!equivalent(&json!(9007199254740992u64),&json!(9007199254740993u64),0.));
    }
    #[test]
    fn missing_ambiguous_duplicate_and_misaligned_reference_do_not_pass(){
        let f=json!({"text":[{"text":"x","px":14},{"text":"x","px":14}],"image":{"size":[10,20]},
            "reference":{"size":[20,20],"width":1},"cursor":null,"n":16,"boxes":[]});
        let run=|q:Value|{
            let mut r=q;r["label"]=json!("size");
            let r:Rule=serde_json::from_value(r).unwrap();r.validate().unwrap();r.evaluate(&f)["status"].clone()
        };
        assert_eq!(run(json!({"at":"/cursor","is":null})),"pass");
        assert_eq!(run(json!({"in":"boxes","by":{"raadius":2},"at":"","absent":true})),"incomplete");
        assert_eq!(run(json!({"at":"/absent","is":null})),"incomplete");
        assert_eq!(run(json!({"in":"text","by":{"text":"x"},"at":"/px","is":14})),"incomplete");
        assert_eq!(run(json!({"in":"text","by":{"text":"x"},"at":"","count":true,"is":1})),"fail");
        assert_eq!(run(json!({"at":"/n","from":"/reference/width","tolerance":100})),"incomplete");
        assert_eq!(run(json!({"at":"/n","is":17,"tolerance":1})),"pass");
        assert_eq!(run(json!({"at":"/n","is":18,"tolerance":1})),"fail");
    }
}
