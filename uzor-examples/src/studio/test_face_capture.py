"""Camera tests without a model, video decoder or network."""
import unittest
from unittest.mock import patch
import numpy as np

import eyelids
import face_capture as face


class FaceCaptureTests(unittest.TestCase):
    def test_virtual_camera_rejects_empty_or_outside_area(self):
        self.assertEqual(face.region("0,0,.24,.31"),(0.,0.,.24,.31))
        for box in ("0,0,1.1,1","0,0,.001,1","nan,0,.2,.3","1,0,0,1","0,0,1"):
            with self.assertRaises(ValueError):
                face.region(box)

    def test_dropout_keeps_the_clock_but_does_not_invent_detections(self):
        points=np.zeros((6,478,3))
        with self.assertRaisesRegex(ValueError,"No visible face"):
            face.convert(points,[None]*len(points))
        seen=[1.,.46,.06,-.07,0.,0.,.1,.2,.3,.2,.12,0.,0.,0.,0.,0.,.47,.53,.27]
        with patch.object(face,"measure",return_value=seen):
            rows,_=face.convert(points,[True,None,None,None,None,True])
        self.assertEqual(len(rows),6)
        self.assertEqual([r[0] for r in rows],[1,0,0,0,0,1])
        for r in rows[1:4]:
            self.assertEqual(r[1:],rows[0][1:])
        self.assertAlmostEqual(rows[4][1],rows[3][1]*.72,places=4)
        self.assertGreater(rows[5][1],rows[4][1])

    def test_calibration_keeps_holdout_frames_out_of_fit(self):
        mesh=np.zeros((8,478,3))
        rows=np.zeros((8,len(face.CHANNELS)))
        rows[:,0]=1.
        rows[:,8:10]=[.46,.57]
        labels=[dict(frame=i,blink=[.3,.5],split="fit" if i<6 else "check") for i in range(8)]
        a=eyelids.fit(mesh,rows,labels)
        labels[-1]["blink"]=[1.,0.]
        b=eyelids.fit(mesh,rows,labels)
        self.assertEqual(a["coefficients"],b["coefficients"])
        self.assertNotEqual(a["evaluation"]["after"],b["evaluation"]["after"])
        corrected=np.asarray(eyelids.apply(mesh,rows,a))
        np.testing.assert_array_equal(corrected[:,:8],rows[:,:8])
        np.testing.assert_array_equal(corrected[:,10:],rows[:,10:])
        for coef in ([1.,0.],[float("nan")]*6,[11.]*6):
            with self.assertRaises(ValueError):
                eyelids.apply(mesh,rows,dict(a,coefficients=coef))
        for bad in (labels[:6],labels+labels[:1]):
            with self.assertRaises(ValueError):
                eyelids.fit(mesh,rows,bad)


if __name__=="__main__":
    unittest.main()
