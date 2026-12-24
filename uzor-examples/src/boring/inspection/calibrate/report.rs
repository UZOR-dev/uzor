//! Offline evidence viewer. Frame data is embedded so local file URLs need no server.
use super::{array,bundle,err,fs,Path,Value,json};

pub(super) fn write(dir:&Path,index:&Value)->Result<(),String>{
    let mut measurements=vec![];
    for row in array(&index["frames"]){
        let Some(stem)=row["frame"].as_str()else{measurements.push(Value::Null);continue};
        let m=bundle::read(&dir.join(format!("{stem}.json")))?;
        measurements.push(json!({"text":m["text"],"targets":m["targets"],"panels":m["panels"],
            "seams":m["seams"],"warnings":m["warnings"],"fonts":m["fonts"],"image":m["image"],
            "events":m["events"],"action":m["action"],"clock":m["clock_ms"],"window":m["window"],
            "reference":m["reference"],"pointer":m["pointer"],"thread":m["thread"]["model"],"feed":m["thread"]["feed"],
            "chips":m["canvas"]["chips"],"bars":m["canvas"]["toolbars"],"omitted":m["omitted"]}));
    }
    let payload=serde_json::to_string(&json!({"index":index,"metrics":measurements})).map_err(err)?
        .replace('<',"\\u003c").replace('>',"\\u003e").replace('&',"\\u0026");
    let page=include_str!("report.html").replacen("@PAYLOAD@",&payload,1);
    fs::write(dir.join("index.html"),page).map_err(err)
}
